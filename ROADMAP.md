# Roadmap

What is being built now and what comes next. Strategy, decision gates, and the
feature backlog are in [DIRECTION.md](DIRECTION.md); an item moves from there
to here once the user approves it. Finished work is in
[CHANGELOG.md](CHANGELOG.md), and the full record of each cycle in
[docs/archive/roadmap-completed-cycles.md](docs/archive/roadmap-completed-cycles.md).

## North star

> Open a text file faster than an IDE. Handle legacy encodings more reliably
> than most modern editors. Feel native on macOS — and on Windows.

## Where things stand (2026-12-24)

The latest published version is `v0.9.0-alpha.1`. `main` is well ahead of it:
the interface and accessibility pass, the dependency and security updates, and
the core review, which fixed several ways to lose text or metadata. Known
defects are fixed as they are found instead of being collected as issues.

## Next: v0.10.0-alpha.1

- [ ] Hands-on checks (next section): two are left, both for the user.
- [ ] Bump the version, close the changelog, tag, and check the draft
  release, following the `release-cycle` skill.
- [ ] With the draft's Windows installer: installing over an open app keeps
  unsaved tabs, and settings from before the rename to Mojidori are still
  found.
- [ ] The user publishes the draft. People on 0.9.0 are then offered the
  update.
- [ ] An installed 0.9.0 updates itself and comes back to the front. Nobody
  has verified a real update before.

### Hands-on checks

The packaged app was driven with real key presses, clicks, and accessibility
actions on 2026-12-23 and 2026-12-24, mostly on GitHub's macOS and Windows
runners. What went wrong is fixed and in the changelog.

Left, because it needs a person at a Mac:

- [ ] Log out of macOS with unsaved text; after logging in, it is there.
- [ ] Listen to VoiceOver read the dialogs, tabs, and menus. The names, roles,
  and focus of most dialogs, the tabs, and the pop-up menus were recorded on
  both systems and look right, as do the menu bar's on macOS. How it sounds was
  not checked.

Done:

- [x] With the settings folder read-only, typing and quitting asks one
  question, and Cancel keeps the app open.
- [x] The questions when saving a file with undecodable bytes, one changed by
  another program (also right after a relaunch), and a hard link.
- [x] macOS: Finder tags survive a save.
- [x] macOS: the menu shortcuts and searching. Word Wrap moved to
  Cmd+Option+Z, because Option+Z types a character.
- [x] Quitting with the window minimized or hidden (hidden only on macOS), and
  with an open or save dialog showing. A quit from outside the app can be
  ignored while such a dialog is open; the text is kept.
- [x] Trim on save, and Replace in Selection.
- [x] A second launch, or opening a file, brings the running window forward,
  also when it is minimized or, on macOS, hidden. Two macOS accounts each run
  their own.
- [x] Window size and position are restored, files open from Finder and, on
  Windows, through their file type, and Reveal in Finder / Explorer shows the
  file.

## Next feature cycles

Approved by the user on 2026-12-24, in this order. Each cycle ends with a
release and a few weeks of daily use; defects found there come first. Sizes
count pull requests: S is one, M two to four, L five or more. v0.11 starts after
v0.10 is out and has been in daily use for two to four weeks; fixes do not wait.

What the cycles have to make true, each proven by a test or a measurement
before we claim it:

- **Nothing changes unless you change it.** Edit one character and save: every
  other byte is the same, also in a file with mixed line endings. Where that is
  impossible, the app says so before saving.
- **A doubtful guess says so.** When a second encoding also fits, you see it
  and can switch with one click.
- **Text does not get lost**, whether the app crashes, the user logs out, or
  another program deletes the file.
- **Large files work like small ones** for finding, going to a line, and
  watching new lines arrive.
- **You can type as soon as the window opens.** Cold start is measured on
  ordinary macOS and Windows machines first; the target follows from that.

### v0.11 — Saving without surprises

- [ ] Files with mixed line endings: lines that were not edited keep the
  ending they had. Today the app asks first, but a save still makes them all
  the same. (M; the save path is a danger domain)
- [ ] Encoding doubt: when several encodings decode without errors, show the
  doubt and offer the alternatives. Known sample: the GB18030 bytes of
  `寄生少女ゆうちゃん` are detected as EUC-JP and decode "cleanly" to other
  characters. Reproduced with the detector alone; reproduce it in the app
  first. (M; danger domain)
- [ ] Non-standard byte sequences in Big5, Shift_JIS, and GBK files: find out
  whether text that was not edited can keep its original bytes. Today the app
  asks, then rewrites them. (M; danger domain)
- [ ] Open a file at a line from the command line (`path:line[:column]`). (S)
- [ ] Choose the language for highlighting by hand. (S)
- [ ] A setting for the tab width. (S)
- [ ] Make column selection easy to find. (S)
- [ ] Warn before printing when only part of a large file is loaded. (S)

### v0.12 — Large files that really work

- [ ] Find searches the whole file, with regular expressions, and can be
  cancelled. Today it only covers the loaded part. (M)
- [ ] Correct line numbers after jumping into a large file. (M; danger domain)
- [ ] Follow a growing file: add only the new part instead of reloading from
  the top. (M; danger domain)
- [ ] Edit files of up to about 50 MB (10 MB today), after the work that scans
  the whole document has been made incremental. (M; danger domain)
- [ ] Page through large UTF-16 files. (M; danger domain)

### v0.13 — Compare and go back

- [ ] Compare two files, or the open text with the version on disk.
  Read-only, no merging. (M; needs a justified new dependency)
- [ ] Keep earlier versions of saved files, up to a size limit, and restore
  them. (M; danger domain)
- [ ] Replace in Files supports capture groups, and every long-running job can
  be cancelled. (S–M; danger domain)
- [ ] Search in all open tabs. (S–M)

### Later

- [ ] Split view in one window. (M)
- [ ] Multiple windows. Needs a design conversation with the user first,
  because it changes backup, restore, and quitting. (L)
- [ ] Try right-to-left text and displays with different scaling, then decide.
- [ ] A new app icon to replace the default one. Deliberately last.

### Outside the cycles

- [ ] Publish the Windows app in the Microsoft Store as an MSIX package. Not
  started; Windows builds stay unsigned until then (DIRECTION.md §3/D2).
- [ ] A Homebrew cask, once there is a stable tag (DIRECTION.md §3/D4).

### Watching

- Command+C right after a double-click once extended the selection. It could
  not be reproduced on 2026-09-20 (details in the archive). If it happens
  again, keep the file, the word, and the pasted text, and reproduce it on a
  copy before changing anything.

## Explicit non-goals

These are out of scope — not "later", but **not what this project is**:

- Plugin system / scripting / macros
- Project panels, file trees, workspace management
- Integrated terminal, debugger, LSP-based intelligence
- FTP/SFTP browsing
- Trying to replace your IDE

## Platform tiers

- **Tier 1:** macOS, Windows — feature parity, CI-built and tested, platform-correct UX on each.
- **Tier 2:** Linux — kept compiling and functional via Tauri (WebKitGTK), but not UX-polished; community contributions welcome.
