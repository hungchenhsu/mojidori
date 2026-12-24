# Judgment overlay: Mojidori (last verified 2026-12-24)

Repo-specific judgment: caution domains, verification, permissions, and where
lessons go. The root [CLAUDE.md](../CLAUDE.md) points here; generic rules live
in each agent's own global configuration. If this file and CLAUDE.md disagree,
CLAUDE.md wins and this file gets fixed. Update the date above when you change
the content.

## 1. Caution domains

Mojidori is a local text editor, so the integrity of users' files is what
payments are to other projects. Silent corruption is the most expensive bug
there is.

- **Save path:** atomic writes (temp file, then rename), hot-exit backup and
  restore.
- **Round trips:** decode and encode of encoding, line endings, and BOM. Decode
  errors must be shown to the user, never rendered as if the text were fine
  (ARCHITECTURE.md hard constraint).
- **IPC boundary:** all disk I/O stays in the Rust core and raw bytes never
  cross IPC (ARCHITECTURE.md hard constraint).
- **Large-file offsets:** CodeMirror counts UTF-16 units, the file counts
  bytes. Never mix the two (a real mistake from 2026-06).
- **Folder-wide writes:** batch conversion and replace in files change many
  files at once and have no undo.
- **Release, tag, publish:** pre-release tags and draft releases are delegated
  to the agent (user decision, 2026-07-15). Publishing, yanking, and deleting
  tags are outward-facing: always ask first.
- **Updater trust chain:** signing keys, signatures, and the feed.

## 2. Verification

The source of truth is CLAUDE.md, "Definition of done". By change:

| Change touches | Minimum verification |
| --- | --- |
| Any code | Definition of done #1 (frontend) and #2 (Rust), normally on GitHub CI |
| Encoding behavior | Also a new or updated round-trip test (#3) |
| Frontend logic that needs no WebView | A unit test in the matching `src/*.test.ts` (#3) |
| `src-tauri/Cargo.lock`, `package-lock.json` | `.github/workflows/security.yml` |
| `.github/workflows/` | `actionlint`; third-party actions pinned to a full commit SHA |
| `README.md` | `README.zh-TW.md` states the same facts |
| Any PR | ROADMAP.md checkbox in the same PR (#4) |

If a cargo command fails for no visible reason, check the fresh-clone `dist/`
note in CLAUDE.md first.

## 3. Permissions

- **Allowed directly (Green):** code and tests under `src/` and `src-tauri/` on a
  feature branch; ROADMAP.md checkboxes; lessons in this file.
- **Propose first (Yellow):** ARCHITECTURE.md; any new runtime dependency; the
  directional parts of DIRECTION.md (decision gates, phase plan, scenario
  playbook, handoff protocol). Promoting a backlog item into
  ROADMAP.md needs the user's sign-off.
- **Ask every time (Red):** publishing a release or deleting a tag; changing the
  repository's visibility (public since 2026-07-15 by user decision).
- **Never (Red):** mention, in any outward-facing text, the one long-established
  Windows text editor the user has ruled out. Every file in this public repo
  is outward-facing. The name is deliberately not written here; Claude's
  auto-memory has it, and other contributors can ask the maintainer. Also never
  call the product "Plume", its former codename, in new text.

## 4. Where lessons go

- Repo-specific operating rules and dead ends: this file.
- Session state and personal preferences: the auto-memory directory
  (`MEMORY.md` is its index).
- Defects found along the way: fix them, in their own pull request if they
  don't belong to the current one. Open an issue only for what is blocked by
  another project or needs the user's decision, and tell the user about it.

### Known dead ends (read before starting)

**Encoding**

- `encoding_rs::Encoding::new_encoder()` returns a *UTF-8* encoder for
  UTF-16LE/BE (its output-encoding rule). A streaming encode to UTF-16 through
  it silently writes the wrong bytes, so `streamreplace.rs` rejects UTF-16.
  Check this before adding any streaming encode.
- ISO-2022-JP is encoding_rs's only stateful encoder, and chardetng does detect
  it. Every byte-level shortcut (chunk passthrough, copying whole lines) must
  exclude it explicitly (`enc == ISO_2022_JP`): raw bytes leave a shift state on
  disk that the encoder doesn't know about, which corrupts text with
  `had_errors = false`. Running the encoder anyway only syncs its own state.
- chardetng has no KOI8-R candidate (only KOI8-U) and no GB18030 candidate (only
  GBK). Logic that waits for it to confirm either one can never pass. Check the
  candidate list before adding a detection or repair hypothesis
  (`MANUAL_ONLY_ENCODINGS` in `src/encodings.ts`; issues #182, #336).
- `mojibake::REPAIR_PAIRS` and `fuzz_roundtrip.rs` (the `MojibakePools` fields
  and the match in `run_mojibake_reversibility_fuzz`) are kept in sync by hand.
  Forgetting one is a runtime panic in the fuzz test, not a compile error.
- A Unicode general category is not a proxy for behavior. `\p{M}` as "can
  compose with the previous character" misses Hangul V/T jamo and U+16D67. Use
  UAX #15 normalization boundaries and verify by scanning planes 0-2 with the
  runtime's own `normalize`; hand-picked fixtures stayed green (`normalize.ts`).
- Measure normalization caches on text with many distinct characters. A
  256-entry cache sped up repetitive text and slowed down real Chinese text, so
  it was dropped. Only code points proven to be identities (ASCII, BMP unified
  CJK) take the fast path; compatibility ideographs must not (#367, #371).

**Files and platforms**

- Keeping a file handle open to follow renames (#280) is not free on Windows:
  even a metadata-only handle with full sharing blocks renaming the parent
  directory. macOS `F_GETPATH` working proves nothing about Windows. Before
  holding any handle, measure what it does to an outside rename, delete, and
  atomic replace. Evidence:
  `src-tauri/tests/rename_handle_probe.rs`, `docs/rename-handle-probe.md`.
- On Windows, a read-only directory still accepts new children. Tests that lock
  a parent directory to force a write failure must be `#[cfg(unix)]`, with a
  comment that the error path itself is platform-independent.
- On Windows, `sync_all` needs a writable handle; a read-only one returns
  `ERROR_ACCESS_DENIED`. Sync the handle you wrote with instead of reopening
  after `fs::copy` (`migrate.rs`).
- Windows `SystemTime` has 100 ns steps. Use multiples of 100 ns in time
  fixtures or the offset silently disappears.
- Build menus inside Tauri's `setup()` (PathResolver state order). Ordinary CI
  tests don't catch startup panics; the startup smoke test does.

**CI and GitHub**

- GitHub's macOS runners load the packaged app's page since at least
  2026-12-24; in July they did not (PR #38). They also accept key presses and
  accessibility calls, so a throwaway branch with its own workflow can drive
  the packaged app on macOS as well as Windows, without needing anyone's
  desktop. The startup benchmark has not been retried there; its times would
  vary with the runner.
- When driving the app on a runner, wait for the editor to appear before the
  first key press, and move the window inside the 1024x768 screen: keys sent
  too early are lost, and a click on a covered button hits the taskbar.
  The first Explorer window of a Windows session opens the folder without
  selecting the file, also for `explorer /select,`; judge Reveal by a later one.
  On macOS runners, telling Finder by AppleScript to open a file fails for
  TextEdit too; select the file with `open -R` and press Cmd+O instead.
- `gh pr checks --watch` right after opening a PR prints "no checks reported"
  and exits 0. Wait until checks are registered (PR #5 merged without CI this
  way).
- "No checks reported" can also mean a merge conflict: GitHub builds no merge
  ref for a conflicting PR, so no workflow starts. Check
  `gh pr view N --json mergeable`; only resolving the conflict helps.
- `gh pr merge --squash --delete-branch` skips *both* branch deletions when a
  worktree holds the branch, although the merge succeeds. Remove the worktree,
  delete both branches by hand, and check `git ls-remote --heads origin`.
- CI installs the current stable Rust, so a new clippy lint can turn `main` red
  between merges. On a red PR, first look at
  `gh run list --branch main --limit 3`; if `main` fails on lint too, fix that
  in its own PR, then run `gh pr update-branch` on the original one. Local
  rustc is usually a version or two behind.
- A hang test that uses `execFileSync` with a timeout must not count build time
  (esbuild bundling) against the limit, or it fails unrelated runs (#334).
- The auto-mode permission classifier sometimes blocks `gh pr merge`. Split the
  compound command and retry once; if it is blocked again, stop and report.

**Dependencies**

- A routine `cargo update` must not move everything. `encoding_rs` and
  `tauri-plugin-updater` each get their own PR. After a refresh, run
  `grep -A1 -E '^name = "(encoding_rs|tauri-plugin-updater)"' src-tauri/Cargo.lock`
  and restore either one with
  `(cd src-tauri && cargo update -p <crate> --precise <version>)` if it moved. Don't pin them
  with `=` in Cargo.toml.
  - `encoding_rs`: the seam tests in `streamcodec.rs` must pass; read its
    changelog for decoder and encoder changes.
  - `tauri-plugin-updater`: re-check the pin test in `updater_errors.rs` and the
    classifier in `src/updaterErrors.ts`. That test is meant to go red when
    upstream rewords the message.
- `tauri` and `@tauri-apps/api`, and each plugin's crate and npm package, must
  share the same major.minor, or the Tauri CLI fails the build.
- `cargo update tauri` can report "Locking 0 packages" although a newer version
  exists: a plugin elsewhere holds a shared `-sys` crate back (`rfd` through
  `tauri-plugin-dialog` held `gtk-sys` in 2026-12). Update them together.
- Dependabot does not see everything. In 2026-12 it reported one Rust advisory
  while `cargo deny` found four more. Trust `security.yml`.
