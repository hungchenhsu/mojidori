//! Removes temporary files that an earlier crash left next to documents.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Between the document's name and the numbers in a temporary file's name.
pub(crate) const MARKER: &str = ".mojidori-tmp-";

/// A running conversion keeps changing its file, so one this old belongs to
/// no one, not even to another computer on a shared volume.
const ABANDONED_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// Exactly the names `tmp_candidate_path` makes.
fn is_temporary_name(name: &str) -> bool {
    let Some((document, numbers)) = name.rsplit_once(MARKER) else {
        return false;
    };
    let numbers: Vec<&str> = numbers.split('-').collect();
    document.len() > 1
        && document.starts_with('.')
        && numbers.len() == 3
        && numbers
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn sweep(dir: &Path, now: SystemTime) {
    let own = format!("{MARKER}{}-", std::process::id());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        // Ours may be older after a long sleep, or by a server's clock.
        if !name
            .to_str()
            .is_some_and(|name| is_temporary_name(name) && !name.contains(&own))
        {
            continue;
        }
        // Doesn't follow a symlink.
        let Ok(meta) = entry.metadata() else { continue };
        let abandoned = meta
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > ABANDONED_AFTER);
        if meta.is_file() && abandoned {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Clean `dir` in the background, once per run. Only for folders the app
/// just wrote to.
pub(crate) fn sweep_once(dir: &Path) {
    static SWEPT: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    let first = SWEPT
        .lock()
        .unwrap()
        .get_or_insert_with(HashSet::new)
        .insert(dir.to_path_buf());
    if first {
        let dir = dir.to_path_buf();
        // Not `thread::spawn`, which panics when no thread can be started:
        // the save this follows has already succeeded.
        let _ = std::thread::Builder::new().spawn(move || sweep(&dir, SystemTime::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_names_the_app_makes() {
        let made = crate::tmp_candidate_path(Path::new("/x"), "a-b.txt");
        assert!(is_temporary_name(
            made.file_name().unwrap().to_str().unwrap()
        ));
        for name in [
            "a.txt",
            ".a.txt",
            ".mojidori-tmp-1-2-3",
            "a.txt.mojidori-tmp-1-2-3",
            ".a.txt.mojidori-tmp-1-2",
            ".a.txt.mojidori-tmp-1-2-3-4",
            ".a.txt.mojidori-tmp-1-2-x",
            ".a.txt.mojidori-tmp-1--3",
            ".a.txt.mojidori-tmp-1-2-3.txt",
        ] {
            assert!(!is_temporary_name(name), "{name}");
        }
    }

    #[test]
    fn removes_only_old_temporary_files() {
        let dir = crate::testutil::temp_path("leftovers-sweep");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let leftover = dir.join(".a.txt.mojidori-tmp-1-2-3");
        let document = dir.join("a.txt");
        let folder = dir.join(".b.txt.mojidori-tmp-1-2-3");
        let ours = crate::tmp_candidate_path(&dir, "a.txt");
        std::fs::write(&ours, "x").unwrap();
        std::fs::write(&leftover, "x").unwrap();
        std::fs::write(&document, "x").unwrap();
        std::fs::create_dir(&folder).unwrap();

        sweep(&dir, SystemTime::now());
        assert!(leftover.exists(), "still in use");

        sweep(&dir, SystemTime::now() + ABANDONED_AFTER * 2);
        assert!(!leftover.exists());
        assert!(document.exists());
        assert!(ours.exists());
        assert!(folder.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
