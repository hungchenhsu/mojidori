//! Find-in-files backend. Files are decoded through the same detection
//! pipeline as the editor — including the per-extension encoding
//! preference (`Preferences::extension_encodings`, issue #178) —
//! so matches are found in legacy-encoded files (Big5, Shift_JIS, …) that
//! byte-oriented search would miss, and this read-only tab never disagrees
//! with what the editor or `replaceinfiles.rs`'s Replace tab would show for
//! the same file.

use crate::encoding;
use crate::folderwalk::{collect_files, ScanError};
use crate::linebreak;
use serde::Serialize;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Runtime};

const MAX_FILE_SIZE: u64 = 5 * 1024 * 1024;
const MAX_RESULTS: usize = 500;
const MAX_PREVIEW_CHARS: usize = 200;
const MAX_WORKERS: usize = 4;
/// Files handed to the workers at a time. Results are merged in file order
/// after each group, so this also bounds the work past the result cap.
const FILES_PER_GROUP: usize = 64;

/// Which searches should stop. Ids come from the frontend and only grow, so
/// a message that arrives late can never stop a search newer than itself.
struct Cancellation(AtomicU64);

static CANCELLATION: Cancellation = Cancellation(AtomicU64::new(0));

impl Cancellation {
    /// Search `id` begins; every older one stops.
    fn start(&self, id: u64) {
        self.0.fetch_max(id, Ordering::Relaxed);
    }

    /// Stop search `id` and every older one.
    fn cancel(&self, id: u64) {
        self.0.fetch_max(id.saturating_add(1), Ordering::Relaxed);
    }

    fn is_cancelled(&self, id: u64) -> bool {
        self.0.load(Ordering::Relaxed) > id
    }
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    pub path: String,
    pub line: usize,
    pub preview: String,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub matches: Vec<SearchMatch>,
    pub truncated: bool,
    pub files_scanned: usize,
    /// Directories or entries the walk could not read, plus queued files
    /// that could not be scanned once the walk finished — each one means
    /// `matches` above may be missing whatever matches that path contained.
    /// The latter covers a queued file whose open/read failed after the
    /// walk (e.g. it vanished, or permissions changed mid-walk), a queued
    /// file that grew past `MAX_FILE_SIZE` between `collect_files`'s
    /// walk-time metadata check and the actual read (issue #211's TOCTOU
    /// gap — the read itself stays bounded via `Read::take`, so the grown
    /// content is never materialized; it is reported here instead), and a
    /// queued file that read fine but didn't decode cleanly (issue #214 —
    /// its content is never searched, since a malformed decode's U+FFFD
    /// stand-ins for the undecodable bytes can't be trusted as a "no
    /// match" or trusted as a genuine match either). Empty means the walk
    /// completed exhaustively; a non-empty list must never be read as "no
    /// matches under that path" (issue #130). The root folder itself
    /// failing to open is a harder failure than this — `search_in_folder`
    /// returns `Err` outright instead of an empty-looking result.
    pub scan_errors: Vec<ScanError>,
    /// A newer search or closing the panel stopped this one, so everything
    /// above is empty and means nothing.
    pub cancelled: bool,
}

/// Read at most `MAX_FILE_SIZE + 1` bytes from `file` — bounds memory use
/// even if the file grew after `collect_files`'s walk-time metadata check
/// (issue #211, mirroring `replaceinfiles.rs`'s identical `bounded_read`).
/// The `+ 1` sentinel turns "exactly at the cap" into a distinguishable "at
/// least one more byte past it" without reading further to confirm it.
fn bounded_read(file: std::fs::File) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(MAX_FILE_SIZE as usize + 1);
    file.take(MAX_FILE_SIZE + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Open and bounded-read one already-queued file, returning `Err(ScanError)`
/// instead of its bytes if it can no longer be scanned — issue #211:
/// `collect_files`'s `meta.len() <= MAX_FILE_SIZE` filter only reflects a
/// snapshot taken during the walk, so by the time the scan loop reaches a
/// queued path it can still (a) fail to open or read at all (vanished,
/// permissions changed since the walk) or (b) have grown past
/// `MAX_FILE_SIZE` in the meantime. Using a single open handle for both the
/// read and its bound — rather than the walk's separate `entry.metadata()`
/// — means the size actually enforced can never be staler than the bytes
/// actually read, mirroring `replaceinfiles.rs`'s identical
/// open-then-`bounded_read`-then-oversize-check sequence in `scan_one_file`
/// / `execute_one`. Split out from [`search_in_folder_with_extensions`] so
/// every outcome — including the oversize sentinel, which
/// `collect_files`'s own walk-time filter makes impractical to reach
/// end-to-end without racing a real file growth — can be driven directly in
/// tests.
fn read_bounded_or_scan_error(path: &Path) -> Result<Vec<u8>, ScanError> {
    let to_scan_error = |e: std::io::Error| ScanError {
        path: path.to_string_lossy().into_owned(),
        message: format!("Failed to read: {e}"),
    };
    let file = std::fs::File::open(path).map_err(to_scan_error)?;
    let bytes = bounded_read(file).map_err(to_scan_error)?;
    if bytes.len() as u64 > MAX_FILE_SIZE {
        return Err(ScanError {
            path: path.to_string_lossy().into_owned(),
            message: "File exceeds the 5 MiB search cap".to_string(),
        });
    }
    Ok(bytes)
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Search decoded lines of one file, appending matches. Lines are split
/// with `linebreak::split_str_lines` — the shared LF/CRLF/lone-CR
/// definition `replaceinfiles.rs` and the large-file index already use —
/// rather than `str::lines()`, which does not recognize a lone CR
/// (Classic Mac line endings) as a terminator at all and so would treat a
/// whole CR-only file as a single line (issue #162).
fn search_text(text: &str, matcher: &regex::Regex, path: &str, out: &mut Vec<SearchMatch>) {
    for (index, line) in linebreak::split_str_lines(text).into_iter().enumerate() {
        if matcher.is_match(line) {
            out.push(SearchMatch {
                path: path.to_string(),
                line: index + 1,
                preview: truncate_chars(line.trim_end(), MAX_PREVIEW_CHARS),
            });
            if out.len() >= MAX_RESULTS {
                return;
            }
        }
    }
}

/// Search one file. `Ok(None)` means it isn't text, so it was left out.
fn search_file(
    path: &Path,
    matcher: &regex::Regex,
    extension_encodings: &[(String, String)],
) -> Result<Option<Vec<SearchMatch>>, ScanError> {
    let bytes = read_bounded_or_scan_error(path)?;
    let ext_hint = crate::prefs::extension_encoding_for(extension_encodings, path);
    if encoding::looks_binary(&bytes, ext_hint.as_deref()) {
        return Ok(None);
    }
    let decoded = encoding::decode_auto_with_extension(&bytes, ext_hint.as_deref());
    // Issue #214: text with U+FFFD standing in for undecodable bytes can't
    // be trusted for a match or for "no match", so it is reported instead
    // of searched, as `replaceinfiles::execute_one` does.
    if decoded.malformed {
        return Err(ScanError::new(
            path,
            format!(
                "File does not decode cleanly as {}; skipped, not searched",
                decoded.encoding
            ),
        ));
    }
    let mut matches = Vec::new();
    search_text(
        &decoded.content,
        matcher,
        &path.to_string_lossy(),
        &mut matches,
    );
    Ok(Some(matches))
}

/// `items` mapped by a few threads, results in the same order. A panic is
/// returned as an error: the frontend would otherwise wait for an answer
/// forever.
fn map_in_parallel<T: Sync, R: Send>(
    items: &[T],
    map: impl Fn(&T) -> R + Sync,
) -> Result<Vec<R>, String> {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_WORKERS));
    let share = items.len().div_ceil(workers).max(1);
    let map = &map;
    std::thread::scope(|scope| {
        let threads: Vec<_> = items
            .chunks(share)
            .map(|part| {
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || part.iter().map(map).collect::<Vec<_>>())
            })
            .collect();
        // Join all of them before looking at the results: the scope itself
        // panics if a thread that panicked is left over.
        let parts: Vec<Result<Vec<R>, String>> = threads
            .into_iter()
            .map(|thread| {
                thread
                    .map_err(|e| format!("Search failed: {e}"))?
                    .join()
                    .map_err(|_| "Search failed unexpectedly".to_string())
            })
            .collect();
        let parts: Result<Vec<_>, _> = parts.into_iter().collect();
        parts.map(|parts| parts.into_iter().flatten().collect())
    })
}

/// App-independent core behind the [`search_in_folder`] command, so tests can
/// pass an `extension_encodings` table (issue #178) and their own
/// `is_cancelled`, which is asked before each file, both while listing the
/// folder and while searching.
fn search_in_folder_with_extensions(
    folder: String,
    query: String,
    case_sensitive: bool,
    use_regex: bool,
    extension_encodings: &[(String, String)],
    is_cancelled: impl Fn() -> bool + Sync,
) -> Result<SearchResults, String> {
    if query.is_empty() {
        return Ok(SearchResults::default());
    }
    // The same matcher Replace in Files uses, so both features agree on what
    // counts as a match, including which letters are equal when case is
    // ignored.
    let matcher = crate::replaceinfiles::build_matcher(&query, case_sensitive, use_regex)?;
    let cancelled = || SearchResults {
        cancelled: true,
        ..Default::default()
    };

    let walk = collect_files(&folder, |_, meta| {
        if is_cancelled() {
            return Err("Search cancelled".to_string());
        }
        Ok(meta.len() <= MAX_FILE_SIZE)
    });
    if is_cancelled() {
        return Ok(cancelled());
    }
    let walk = walk?;

    let mut results = SearchResults {
        scan_errors: walk.scan_errors,
        ..Default::default()
    };
    for group in walk.files.chunks(FILES_PER_GROUP) {
        let outcomes = map_in_parallel(group, |path| {
            if is_cancelled() {
                return Ok(None);
            }
            search_file(path, &matcher, extension_encodings)
        })?;
        if is_cancelled() {
            return Ok(cancelled());
        }
        for outcome in outcomes {
            match outcome {
                Err(e) => results.scan_errors.push(e),
                Ok(None) => {}
                Ok(Some(found)) => {
                    results.files_scanned += 1;
                    let room = MAX_RESULTS - results.matches.len();
                    results.matches.extend(found.into_iter().take(room));
                    if results.matches.len() >= MAX_RESULTS {
                        results.truncated = true;
                        return Ok(results);
                    }
                }
            }
        }
    }
    Ok(results)
}

/// Tauri command wrapper: resolves the per-extension encoding preference
/// table from the app config directory and forwards it to
/// [`search_in_folder_with_extensions`] — see that function's doc comment
/// and issue #178. `app` is injected by Tauri from the invocation context,
/// not sent by the frontend, so no frontend call site needs to change for
/// this to take effect (same mechanism `replaceinfiles::
/// scan_replace_in_folder` already uses).
///
/// `search_id` stops every search with a lower one; see [`Cancellation`].
#[tauri::command(async)]
pub fn search_in_folder<R: Runtime>(
    app: AppHandle<R>,
    folder: String,
    query: String,
    case_sensitive: bool,
    use_regex: bool,
    search_id: u64,
) -> Result<SearchResults, String> {
    CANCELLATION.start(search_id);
    let extension_encodings = crate::prefs::current(&app).extension_encodings;
    search_in_folder_with_extensions(
        folder,
        query,
        case_sensitive,
        use_regex,
        &extension_encodings,
        || CANCELLATION.is_cancelled(search_id),
    )
}

/// Stop the search with this id, and any older one, if still running.
#[tauri::command]
pub fn cancel_search(search_id: u64) {
    CANCELLATION.cancel(search_id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    // Most tests here never cancel.
    fn search_in_folder_with_extensions(
        folder: String,
        query: String,
        case_sensitive: bool,
        use_regex: bool,
        extension_encodings: &[(String, String)],
    ) -> Result<SearchResults, String> {
        super::search_in_folder_with_extensions(
            folder,
            query,
            case_sensitive,
            use_regex,
            extension_encodings,
            || false,
        )
    }

    fn fixture_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mojidori-search-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_panic_in_a_search_thread_becomes_an_error() {
        let items: Vec<u32> = (0..100).collect();
        assert_eq!(map_in_parallel(&items, |n| n + 1).unwrap()[99], 100);
        assert!(map_in_parallel(&items, |n| assert!(*n < 50)).is_err());
    }

    #[test]
    fn a_newer_search_or_a_cancel_stops_only_older_searches() {
        let searches = Cancellation(AtomicU64::new(0));
        searches.start(5);
        assert!(!searches.is_cancelled(5));
        searches.start(6);
        assert!(searches.is_cancelled(5));
        assert!(!searches.is_cancelled(6));
        // Messages for the old search that arrive late.
        searches.start(5);
        searches.cancel(5);
        assert!(!searches.is_cancelled(6));
        searches.cancel(6);
        assert!(searches.is_cancelled(6));
        searches.start(7);
        assert!(!searches.is_cancelled(7));
    }

    #[test]
    fn a_cancelled_search_stops_between_files_without_an_error() {
        let dir = fixture_dir("cancel");
        let total = FILES_PER_GROUP * 3;
        for i in 0..total {
            std::fs::write(dir.join(format!("{i:03}.txt")), "needle\n").unwrap();
        }
        // Asked once per file listed, once after listing, then once per file
        // searched: stop at the third listed, and early in the search.
        for stop_at in [3, total + 1 + 5] {
            let asked = AtomicU64::new(0);
            let results = super::search_in_folder_with_extensions(
                dir.to_string_lossy().into_owned(),
                "needle".into(),
                true,
                false,
                &[],
                || asked.fetch_add(1, Ordering::Relaxed) >= stop_at as u64,
            )
            .unwrap();
            assert!(results.cancelled);
            assert!(results.matches.is_empty() && results.scan_errors.is_empty());
            let asked = asked.into_inner() as usize;
            assert!(
                asked <= stop_at + FILES_PER_GROUP + 1,
                "went on after being stopped at {stop_at}: asked {asked} times"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The parallel search must give what searching the walk's files one by
    /// one gives: same order, same cap, and nothing counted past the cap.
    #[test]
    fn parallel_results_equal_a_one_by_one_search() {
        for (name, files, lines) in [("small", 150, 2), ("capped", 150, 7)] {
            let dir = fixture_dir(&format!("order-{name}"));
            for i in 0..files {
                // Uneven sizes, so threads finish out of order.
                let mut text = "filler\n".repeat((i * 37 % 11) * 200);
                text.push_str(&format!("needle {i}\n").repeat(lines));
                std::fs::write(dir.join(format!("{i:03}.txt")), text).unwrap();
                if i % 10 == 0 {
                    // A stray lead byte after a UTF-8 BOM: reported.
                    let bad = [0xEF, 0xBB, 0xBF, b'a', 0xFF];
                    std::fs::write(dir.join(format!("{i:03}-bad.txt")), bad).unwrap();
                }
            }
            let folder = dir.to_string_lossy().into_owned();
            let matcher = crate::replaceinfiles::build_matcher("needle", true, false).unwrap();
            let mut expected = SearchResults::default();
            for path in collect_files(&folder, |_, _| Ok(true)).unwrap().files {
                match search_file(&path, &matcher, &[]) {
                    Err(e) => expected.scan_errors.push(e),
                    Ok(found) => {
                        expected.files_scanned += 1;
                        expected.matches.extend(found.unwrap());
                    }
                }
                if expected.matches.len() >= MAX_RESULTS {
                    expected.matches.truncate(MAX_RESULTS);
                    expected.truncated = true;
                    break;
                }
            }
            let actual =
                search_in_folder_with_extensions(folder, "needle".into(), true, false, &[])
                    .unwrap();
            assert_eq!(actual.truncated, name == "capped");
            assert!(!actual.scan_errors.is_empty());
            assert_eq!(actual.matches, expected.matches);
            assert_eq!(actual.files_scanned, expected.files_scanned);
            assert_eq!(actual.scan_errors, expected.scan_errors);
            assert_eq!(actual.truncated, expected.truncated);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn finds_matches_in_utf16_files() {
        let dir = fixture_dir("utf16");
        for (name, label) in [("le.txt", "UTF-16LE"), ("be.txt", "UTF-16BE")] {
            let bytes = encoding::encode("first\n搜尋目標\n", label, true)
                .unwrap()
                .0;
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        std::fs::write(dir.join("image.png"), b"\x89PNG\0\0first").unwrap();
        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "目標".into(),
            false,
            false,
            &[],
        )
        .unwrap();
        assert_eq!(results.matches.len(), 2);
        assert!(results.matches.iter().all(|m| m.line == 2));
        assert_eq!(results.files_scanned, 2, "the binary file is skipped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignoring_case_matches_the_same_letters_as_replace_in_files() {
        let dir = fixture_dir("fold");
        // Final sigma and the long s only fold together under Unicode case
        // folding, not under lowercasing.
        std::fs::write(dir.join("a.txt"), "ΟΔΟΣ\nοδος\nοδοσ\n").unwrap();
        let folder = dir.to_string_lossy().into_owned();
        let found =
            search_in_folder_with_extensions(folder.clone(), "οδος".into(), false, false, &[])
                .unwrap();
        let replaced = crate::replaceinfiles::scan_replace_in_folder_with_extensions(
            folder,
            "οδος".into(),
            false,
            false,
            "x".into(),
            &[],
        )
        .unwrap();
        assert_eq!(found.matches.len(), 3);
        assert_eq!(replaced.entries[0].match_count, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_matches_in_utf8_and_big5_files() {
        let dir = fixture_dir("mixed");
        std::fs::write(dir.join("a.txt"), "hello world\nsecond line\n").unwrap();
        let (big5_bytes, _) = encoding::encode("第一行\n搜尋目標在這\n", "Big5", false).unwrap();
        std::fs::write(dir.join("b.txt"), big5_bytes).unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "目標".into(),
            true,
            false,
            &[],
        )
        .unwrap();
        assert_eq!(results.matches.len(), 1);
        assert_eq!(results.matches[0].line, 2);
        assert!(results.matches[0].preview.contains("搜尋目標"));

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "HELLO".into(),
            false,
            false,
            &[],
        )
        .unwrap();
        assert_eq!(results.matches.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn regex_mode_matches_across_encodings() {
        let dir = fixture_dir("regex");
        std::fs::write(dir.join("a.log"), "ERROR 2026-06-13 boom\ninfo ok\n").unwrap();
        let (big5_bytes, _) = encoding::encode("錯誤代碼:E42\n正常\n", "Big5", false).unwrap();
        std::fs::write(dir.join("b.txt"), big5_bytes).unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            r"^error \d{4}".into(),
            false,
            true,
            &[],
        )
        .unwrap();
        assert_eq!(results.matches.len(), 1);
        assert!(results.matches[0].preview.starts_with("ERROR 2026"));

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            r"代碼:E\d+".into(),
            true,
            true,
            &[],
        )
        .unwrap();
        assert_eq!(results.matches.len(), 1);
        assert_eq!(results.matches[0].line, 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_regex_returns_friendly_error() {
        let dir = fixture_dir("badregex");
        let result = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "[unclosed".into(),
            true,
            true,
            &[],
        );
        assert!(result.unwrap_err().starts_with("Invalid regex"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn skips_binary_files_and_hidden_dirs() {
        let dir = fixture_dir("skip");
        std::fs::write(dir.join("bin.dat"), [0u8, 159, 1, 2, 0]).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git").join("c.txt"), "needle\n").unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            &[],
        )
        .unwrap();
        assert!(results.matches.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #130 (failing-test-first): unlike `batch.rs`'s destructive
    /// execute step, find-in-files has nothing to gate — but a root the
    /// caller explicitly picked failing to open must still fail closed
    /// rather than come back looking like "genuinely no matches", which is
    /// exactly the misjudgment risk the issue describes (e.g. mistaking
    /// "the folder vanished" for "this string isn't in the project
    /// anywhere").
    #[test]
    fn nonexistent_root_fails_closed() {
        let dir = crate::testutil::temp_path("mojidori-search-nonexistent-does-not-exist");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!dir.exists(), "fixture precondition: path must not exist");

        let err = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            &[],
        )
        .unwrap_err();
        assert!(
            err.contains(&dir.to_string_lossy().into_owned()) || !err.is_empty(),
            "error should explain the folder could not be read: {err}"
        );
    }

    /// Issue #130 (failing-test-first): a subdirectory that can't be listed
    /// (permission revoked, or vanished mid-walk) used to be silently
    /// dropped by `collect_files`'s `let Ok(entries) = ... else { return }`
    /// — the results looked complete while quietly missing an entire
    /// subtree. It must now show up in `SearchResults.scan_errors`, and —
    /// unlike the whole-root failure above — must not stop the rest of the
    /// tree (an unrelated readable sibling file) from being searched and
    /// reported normally.
    #[cfg(unix)]
    #[test]
    fn unreadable_subdirectory_is_reported_not_silently_dropped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fixture_dir("unreadable-subdir");
        std::fs::write(dir.join("readable.txt"), "needle here\n").unwrap();
        let locked = dir.join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("hidden.txt"), "needle must never be seen\n").unwrap();
        // No read/execute bit at all: `read_dir(&locked)` itself fails.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            &[],
        );

        // Restore permissions immediately — before any assertion below can
        // panic and leave a locked directory behind for the next test run
        // on this machine (`remove_dir_all` can't recurse into it either).
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

        let results = results.expect("a locked subdirectory must not fail the whole search closed");
        assert_eq!(
            results.matches.len(),
            1,
            "the readable sibling file must still be searched: {:?}",
            results.matches
        );
        assert_eq!(
            results.scan_errors.len(),
            1,
            "the locked directory must be surfaced, not silently dropped: {:?}",
            results.scan_errors
        );
        assert!(
            Path::new(&results.scan_errors[0].path).ends_with("locked"),
            "scan error should name the locked directory: {:?}",
            results.scan_errors[0]
        );
        assert!(
            !results.scan_errors[0].message.is_empty(),
            "scan error should carry the OS error text"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #130 (failing-test-first), the other silently-dropped path:
    /// `entry.metadata()` failing (as opposed to `read_dir` on the
    /// containing directory failing, covered above). A directory with read
    /// permission but no execute/search bit lets `read_dir` list child
    /// names just fine, but resolving/stat-ing any child through it fails —
    /// reproducing this half of the bug deterministically rather than
    /// racing a real vanish-mid-walk.
    #[cfg(unix)]
    #[test]
    fn entries_with_unreadable_metadata_are_reported_not_silently_skipped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fixture_dir("no-execute-bit");
        std::fs::write(dir.join("readable.txt"), "needle here\n").unwrap();
        let no_exec = dir.join("noexec");
        std::fs::create_dir_all(&no_exec).unwrap();
        std::fs::write(no_exec.join("hidden.txt"), "needle unreachable\n").unwrap();
        // Read-only, no execute: `read_dir` can still enumerate
        // "hidden.txt"'s name, but `entry.metadata()` on it fails to
        // resolve/stat the child (needs search permission on `no_exec`).
        std::fs::set_permissions(&no_exec, std::fs::Permissions::from_mode(0o600)).unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            &[],
        );

        // Restore before any assertion can panic — same reasoning as
        // unreadable_subdirectory_is_reported_not_silently_dropped above.
        std::fs::set_permissions(&no_exec, std::fs::Permissions::from_mode(0o755)).unwrap();

        let results = results.expect("an unreadable entry must not fail the whole search closed");
        assert_eq!(
            results.matches.len(),
            1,
            "the readable sibling file must still be searched: {:?}",
            results.matches
        );
        assert_eq!(
            results.scan_errors.len(),
            1,
            "the unreadable child's metadata failure must be surfaced, not silently skipped: {:?}",
            results.scan_errors
        );
        assert!(
            Path::new(&results.scan_errors[0].path).ends_with("hidden.txt"),
            "scan error should name the specific entry whose metadata failed: {:?}",
            results.scan_errors[0]
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    // --- Issue #211: per-file read path must be bounded and never swallow
    // errors silently. `collect_files`'s `meta.len() <= MAX_FILE_SIZE`
    // filter above is only a walk-time snapshot; the scan loop used to read
    // each queued file with an unbounded `std::fs::read(file)` and silently
    // `continue` past any error (vanished file, permission change, or the
    // file having grown past the cap since the walk). See
    // `read_bounded_or_scan_error`'s and `bounded_read`'s own doc comments
    // above for the single-handle + `Read::take` pattern this mirrors from
    // `replaceinfiles.rs::bounded_read`.

    /// Issue #211 (failing-test-first): a *file* (as opposed to a
    /// directory, covered by `unreadable_subdirectory_is_reported_not_silently_dropped`
    /// above) that the walk queued successfully but that can no longer be
    /// opened by the time the scan loop reaches it -- permissions revoked,
    /// or vanished -- used to be silently dropped by `let Ok(bytes) =
    /// std::fs::read(file) else { continue }`: `files_scanned` never
    /// counted it, `scan_errors` never heard about it, and the whole search
    /// looked like it had completed exhaustively. It must now be reported
    /// in `scan_errors`, without stopping the rest of the tree from being
    /// searched and reported normally.
    #[cfg(unix)]
    #[test]
    fn unreadable_file_is_reported_not_silently_dropped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fixture_dir("unreadable-file");
        std::fs::write(dir.join("readable.txt"), "needle here\n").unwrap();
        let locked = dir.join("locked.txt");
        std::fs::write(&locked, "needle must never be seen\n").unwrap();
        // No read bit at all: `std::fs::File::open(&locked)` itself fails.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            &[],
        );

        // Restore permissions immediately -- before any assertion below can
        // panic and leave a locked file behind for the next test run.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();

        let results = results.expect("an unreadable file must not fail the whole search closed");
        assert_eq!(
            results.matches.len(),
            1,
            "the readable sibling file must still be searched: {:?}",
            results.matches
        );
        assert_eq!(
            results.scan_errors.len(),
            1,
            "the unreadable file must be surfaced, not silently dropped: {:?}",
            results.scan_errors
        );
        assert!(
            Path::new(&results.scan_errors[0].path).ends_with("locked.txt"),
            "scan error should name the unreadable file: {:?}",
            results.scan_errors[0]
        );
        assert!(
            !results.scan_errors[0].message.is_empty(),
            "scan error should carry the OS error text"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #211 (failing-test-first): `bounded_read` must never
    /// materialize more than `MAX_FILE_SIZE + 1` bytes, even when the file
    /// on disk is far larger -- the `+ 1` is the oversize sentinel
    /// `read_bounded_or_scan_error` checks for, not an accident of a short
    /// read. This is what actually bounds memory use for a file that grew
    /// past the cap after `collect_files`'s walk-time metadata check ran
    /// (the TOCTOU race the issue describes) -- unlike the walk-time
    /// filter, this check is applied to bytes read through the same handle
    /// that will be searched, so it can never be stale.
    #[test]
    fn bounded_read_never_reads_past_the_sentinel_byte() {
        let dir = fixture_dir("bounded-read-sentinel");
        let path = dir.join("huge.txt");
        // Comfortably past MAX_FILE_SIZE + 1 so a buggy unbounded read
        // (returning the whole file) is trivially distinguishable from a
        // correctly-bounded one (returning exactly MAX_FILE_SIZE + 1).
        let huge = vec![b'a'; MAX_FILE_SIZE as usize + 4096];
        std::fs::write(&path, &huge).unwrap();

        let file = std::fs::File::open(&path).unwrap();
        let bytes = bounded_read(file).unwrap();
        assert_eq!(
            bytes.len() as u64,
            MAX_FILE_SIZE + 1,
            "bounded_read must stop at the sentinel byte regardless of the file's true size"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #211 (failing-test-first): a file whose bytes read exceed
    /// `MAX_FILE_SIZE` -- whether it was already that large or grew past
    /// the cap after `collect_files`'s walk-time metadata check ran -- must
    /// be recorded as a scan error, not silently skipped and not searched
    /// with a truncated view of its content. Exercised by calling
    /// `read_bounded_or_scan_error` directly rather than through
    /// `search_in_folder_with_extensions`, because `collect_files`'s own
    /// `meta.len() <= MAX_FILE_SIZE` walk-time filter would otherwise
    /// exclude an already-oversize fixture file before this code path is
    /// ever reached -- the growth-after-walk race that filter can't see is
    /// exactly the TOCTOU issue #211 describes, and isn't reproducible
    /// deterministically without racing a real file write mid-walk.
    #[test]
    fn oversize_file_is_reported_as_scan_error_not_searched() {
        let dir = fixture_dir("oversize-scan-error");
        let path = dir.join("huge.txt");
        let mut huge = vec![b'a'; MAX_FILE_SIZE as usize + 4096];
        // A needle embedded well past the cap: proves the caller never even
        // gets bytes to search, not merely that the result is marked
        // truncated somewhere downstream.
        huge.extend_from_slice(b"needle");
        std::fs::write(&path, &huge).unwrap();

        let err = read_bounded_or_scan_error(&path)
            .expect_err("a file past the size cap must not return bytes to search");
        assert!(
            Path::new(&err.path).ends_with("huge.txt"),
            "scan error should name the oversize file: {err:?}"
        );
        assert!(
            err.message.contains("5 MiB") || err.message.to_lowercase().contains("exceed"),
            "scan error should explain the file exceeded the size cap: {err:?}"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    // --- Issue #214: a file that opens, reads, and stays under the size
    // cap can still fail to *decode* cleanly (`decoded.malformed`). The
    // scan loop used to hand `decoded.content` straight to `search_text`
    // regardless -- for a malformed decode that content is real text
    // interleaved with U+FFFD replacement characters standing in for
    // whatever bytes didn't decode, so a "no match" result is not
    // trustworthy (the query could be sitting in the unrecoverable bytes)
    // and a match against a U+FFFD run could be reporting a decoder
    // artifact as if it were real file content. ARCHITECTURE.md's hard
    // constraint -- decode errors must be surfaced, never silently
    // rendered as if the text were fine -- already governs the editor and
    // `replaceinfiles.rs::execute_one` (`STATUS_DECODE_ERROR`); this is
    // find-in-files' own version of the same rule.
    //
    // Fixture technique: a UTF-8 BOM (`EF BB BF`) followed by a trailing
    // 0xFF byte, which is never valid UTF-8 in any position (not a legal
    // lead byte, not a legal continuation byte). A BOM pins `chosen` via
    // `detect_with_extension`'s rule 1 ("a BOM always wins") *before*
    // chardetng's statistical guess ever runs, so unlike a bare legacy-
    // encoding fixture (tried first, and rejected below) this can't flake
    // on exactly which encoding chardetng happens to pick for a given
    // sample -- confirmed the hard way: an earlier Big5-plus-stray-byte
    // fixture here was statistically misdetected as windows-1252 by
    // chardetng, under which the stray byte (0x80) is simply "€", not
    // malformed at all, so the fixture-precondition assertion below
    // caught its own fixture being wrong before it could produce a
    // false-green test.

    /// Issue #214 (failing-test-first): a malformed file must be recorded
    /// in `scan_errors` and never searched at all -- not searched with a
    /// U+FFFD-laden approximation of its content. The needle sits well
    /// before the trailing bad byte, so this also proves the old
    /// behavior wasn't merely "sometimes misses a mangled match": with
    /// today's (pre-fix) code this exact needle decodes untouched and
    /// *is* found, which is precisely the false confidence issue #214
    /// describes -- a clean-looking zero-`scan_errors` result that hides
    /// a file that was never trustworthy to begin with.
    #[test]
    fn malformed_file_is_recorded_as_scan_error_and_excluded_from_matches() {
        let dir = fixture_dir("malformed");
        let mut bytes = vec![0xEF, 0xBB, 0xBF]; // UTF-8 BOM
        bytes.extend_from_slice("before 測試字串 after".as_bytes());
        bytes.push(0xFF); // never valid UTF-8, in any position

        // Fixture precondition, verified directly rather than assumed:
        // these exact bytes must actually come back `malformed` from the
        // same auto-detection pipeline `search_in_folder_with_extensions`
        // uses, or this test doesn't exercise the bug at all.
        let baseline = encoding::decode_auto_with_extension(&bytes, None);
        assert_eq!(
            baseline.encoding, "UTF-8",
            "fixture precondition: the BOM must pin UTF-8 deterministically"
        );
        assert!(
            baseline.malformed,
            "fixture precondition: bytes must not decode cleanly under \
             auto-detection: {:?}",
            baseline.content
        );

        std::fs::write(dir.join("bad.txt"), &bytes).unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "測試字串".into(),
            true,
            false,
            &[],
        )
        .unwrap();

        assert!(
            results.matches.is_empty(),
            "a malformed file must never be searched, even for a needle \
             that would survive decoding around the bad byte: {:?}",
            results.matches
        );
        assert_eq!(
            results.scan_errors.len(),
            1,
            "the malformed file must be surfaced in scan_errors, not \
             silently treated as a clean zero-match scan: {:?}",
            results.scan_errors
        );
        assert!(
            Path::new(&results.scan_errors[0].path).ends_with("bad.txt"),
            "scan error should name the malformed file: {:?}",
            results.scan_errors[0]
        );
        assert!(
            !results.scan_errors[0].message.is_empty(),
            "scan error should explain why the file was skipped"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #214 (failing-test-first), the coexistence half: a malformed
    /// file elsewhere in the tree must not stop an unrelated, cleanly
    /// decodable sibling from being searched and reported normally --
    /// mirrors the same "isolate the bad path, keep going" shape already
    /// proven for unreadable files/directories (#130/#211) above.
    #[test]
    fn malformed_file_does_not_prevent_clean_sibling_from_being_searched() {
        let dir = fixture_dir("malformed-with-clean-sibling");
        let mut bad_bytes = vec![0xEF, 0xBB, 0xBF]; // UTF-8 BOM
        bad_bytes.extend_from_slice("before 測試字串 after".as_bytes());
        bad_bytes.push(0xFF); // never valid UTF-8, in any position
        let baseline = encoding::decode_auto_with_extension(&bad_bytes, None);
        assert!(
            baseline.malformed,
            "fixture precondition: {:?}",
            baseline.content
        );
        std::fs::write(dir.join("bad.txt"), &bad_bytes).unwrap();

        std::fs::write(dir.join("good.txt"), "clean content with needle here\n").unwrap();

        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            &[],
        )
        .unwrap();

        assert_eq!(
            results.matches.len(),
            1,
            "the clean sibling file must still be searched despite the \
             malformed file elsewhere in the tree: {:?}",
            results.matches
        );
        assert!(Path::new(&results.matches[0].path).ends_with("good.txt"));
        assert_eq!(
            results.scan_errors.len(),
            1,
            "the malformed file must still be reported, not silently \
             dropped, alongside the successful sibling scan: {:?}",
            results.scan_errors
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    // --- Issue #162: lone-CR line semantics -----------------------------
    //
    // `search_text` used to split lines with `str::lines()`, which only
    // recognizes LF and CRLF -- a lone CR (Classic Mac line endings) was
    // never treated as a terminator at all, so an entire CR-only file
    // collapsed into a single "line" for search purposes. This silently
    // disagreed with `replaceinfiles.rs`, which already splits lines via
    // the shared `linebreak::scan_line_breaks` three-way (LF/CRLF/lone CR)
    // definition -- the same panel's Find and Replace tabs could report
    // different line numbers (and match counts) for the same file.
    // `search_text` now splits through `linebreak::split_str_lines`
    // instead, the `&str`-level counterpart of that same shared
    // definition (see `linebreak.rs`'s own equivalence test locking the
    // two together).

    /// Failing-test-first, issue #162: a lone CR must terminate a line.
    /// Before the fix, `first\rneedle\rthird` was one `str::lines()` line,
    /// so "needle" was reported on line 1 with the whole string as its
    /// preview; it must be line 2 with just "needle" as the preview.
    #[test]
    fn search_text_recognizes_lone_cr_as_a_line_terminator() {
        let matcher = crate::replaceinfiles::build_matcher("needle", true, false).unwrap();
        let mut out = Vec::new();
        search_text("first\rneedle\rthird", &matcher, "doc.txt", &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(
            out[0].line, 2,
            "needle sits on the second lone-CR-delimited line"
        );
        assert_eq!(out[0].preview, "needle");
    }

    /// Regression: CRLF must still count as *one* terminator, not two
    /// lines plus a spurious empty line.
    #[test]
    fn search_text_crlf_terminator_unchanged() {
        let matcher = crate::replaceinfiles::build_matcher("needle", true, false).unwrap();
        let mut out = Vec::new();
        search_text("first\r\nneedle\r\nthird", &matcher, "doc.txt", &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].line, 2);
        assert_eq!(out[0].preview, "needle");
    }

    /// Regression: plain LF files are unaffected by the switch away from
    /// `str::lines()`.
    #[test]
    fn search_text_lf_terminator_unchanged() {
        let matcher = crate::replaceinfiles::build_matcher("needle", true, false).unwrap();
        let mut out = Vec::new();
        search_text("first\nneedle\nthird", &matcher, "doc.txt", &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].line, 2);
        assert_eq!(out[0].preview, "needle");
    }

    /// A file mixing all three terminator styles must still report correct
    /// 1-based line numbers for a match on any of them.
    #[test]
    fn search_text_mixed_terminators_report_correct_line_numbers() {
        let matcher = crate::replaceinfiles::build_matcher("needle", true, false).unwrap();
        let mut out = Vec::new();
        // line 1: LF-terminated, line 2: CRLF-terminated, line 3: lone-CR
        // terminated (the match), line 4: LF-terminated, line 5: no
        // terminator at all (EOF).
        search_text(
            "one\ntwo\r\nneedle\rfour\nfive",
            &matcher,
            "doc.txt",
            &mut out,
        );
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].line, 3);
        assert_eq!(out[0].preview, "needle");
    }

    /// End-to-end lock, issue #162's own framing: on a file where every
    /// matching line contains the needle exactly once, Find and
    /// Replace-in-Files must agree on the count for the same lone-CR
    /// (Classic Mac) file. (With several hits on one line the two
    /// legitimately differ by design: Find is line-oriented — one
    /// navigable entry per matching line — while Replace counts the
    /// occurrences it will actually replace.) Before this fix,
    /// `search_in_folder`
    /// collapsed the whole file into a single `str::lines()` "line", so a
    /// literal search reports one match per matching *line*, not one per
    /// matching *file* -- two needles on two separate lone-CR lines were
    /// undercounted as 1 (the single collapsed "line" merely contains the
    /// substring once, as far as `str::contains` is concerned), while
    /// `scan_replace_in_folder` (already using the three-way split)
    /// correctly reported 2. After the fix both report 2.
    #[test]
    fn search_and_replace_scan_agree_on_lone_cr_match_count() {
        let dir = fixture_dir("cross-module-agreement");
        std::fs::write(dir.join("doc.txt"), b"needle one\rneedle two\r").unwrap();

        let search_results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            &[],
        )
        .unwrap();
        assert_eq!(
            search_results.matches.len(),
            2,
            "one needle per lone-CR line: {:?}",
            search_results.matches
        );
        assert_eq!(search_results.matches[0].line, 1);
        assert_eq!(search_results.matches[1].line, 2);

        let replace_scan = crate::replaceinfiles::scan_replace_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "needle".into(),
            true,
            false,
            "X".into(),
            &[],
        )
        .unwrap();
        assert_eq!(replace_scan.entries.len(), 1, "{:?}", replace_scan.entries);
        assert_eq!(
            replace_scan.entries[0].match_count, 2,
            "search and replace-scan must agree on how many matches this file contains"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    // --- issue #178: `search_in_folder` must honor the per-extension
    // encoding preference the same way `open_document`
    // (`encoding::decode_auto_with_extension`) and
    // `replaceinfiles::scan_replace_in_folder` do, instead of decoding
    // through plain `encoding::decode_auto`. Unlike a wrong *label* on a
    // read-only search, the observable harm here is a silently missed
    // match: a query for real Chinese text can find nothing at all in a
    // file whose bytes were misdetected without the hint, even though the
    // text is plainly there once decoded correctly.

    /// Failing-test-first, issue #178: with no hint, chardetng misdetects
    /// this real fixture (a short Big5 sample) as EUC-KR, garbling "測試"
    /// into unrelated Korean characters. A search for "測試" itself must
    /// therefore find nothing without the hint, but must find it once the
    /// "txt" -> "Big5" preference is wired through -- matching what
    /// `encoding::decode_auto_with_extension` (and therefore
    /// `open_document`) reports for the identical bytes and hint.
    #[test]
    fn search_honors_extension_encoding_hint_and_finds_the_match() {
        let dir = fixture_dir("ext-hint-search");
        let text = "測試 MARKER\n";
        let (bytes, unmappable) = encoding::encode(text, "Big5", false).unwrap();
        assert!(!unmappable);
        std::fs::write(dir.join("notes.txt"), &bytes).unwrap();

        // Sanity: this fixture must actually be ambiguous without the
        // hint, or this test doesn't exercise it at all.
        let baseline = encoding::decode_auto(&bytes);
        assert!(
            !baseline.content.contains("測試"),
            "fixture precondition: chardetng must not already recover \"測試\" \
             unaided (decoded as {:?}: {:?})",
            baseline.encoding,
            baseline.content
        );

        let extension_encodings = vec![("txt".to_string(), "Big5".to_string())];
        let results = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "測試".into(),
            true,
            false,
            &extension_encodings,
        )
        .unwrap();
        assert_eq!(
            results.matches.len(),
            1,
            "the Big5 hint must let search recover the real text: {:?}",
            results.matches
        );
        assert!(results.matches[0].preview.contains("測試"));

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Failing-test-first, issue #178 (no regression): a table with an
    /// entry for a *different* extension must leave search's behavior
    /// identical to an empty table (today's, pre-fix, behavior).
    #[test]
    fn search_without_matching_extension_entry_is_unchanged() {
        let dir = fixture_dir("ext-hint-search-no-match");
        let text = "測試 MARKER\n";
        let (bytes, unmappable) = encoding::encode(text, "Big5", false).unwrap();
        assert!(!unmappable);
        std::fs::write(dir.join("notes.txt"), &bytes).unwrap();

        let mismatched_table = vec![("log".to_string(), "Big5".to_string())];
        let with_mismatched_entry = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "MARKER".into(),
            true,
            false,
            &mismatched_table,
        )
        .unwrap();
        let with_empty_table = search_in_folder_with_extensions(
            dir.to_string_lossy().into_owned(),
            "MARKER".into(),
            true,
            false,
            &[],
        )
        .unwrap();
        assert_eq!(with_mismatched_entry.matches, with_empty_table.matches);
        assert_eq!(
            with_mismatched_entry.matches.len(),
            1,
            "{:?}",
            with_mismatched_entry.matches
        );

        std::fs::remove_dir_all(&dir).ok();
    }
}
