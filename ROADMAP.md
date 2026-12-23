# Roadmap

What is being built now and what comes next. Strategy, decision gates, and the
feature backlog are in [DIRECTION.md](DIRECTION.md); an item moves from there
to here once the user approves it. Finished work is in
[CHANGELOG.md](CHANGELOG.md), and the full record of each cycle in
[docs/archive/roadmap-completed-cycles.md](docs/archive/roadmap-completed-cycles.md).

## North star

> Open a text file faster than an IDE. Handle legacy encodings more reliably
> than most modern editors. Feel native on macOS — and on Windows.

## Where things stand (2026-12-23)

The latest published version is `v0.9.0-alpha.1`. `main` is well ahead of it:
the interface and accessibility pass, the dependency and security updates, and
the core review, which fixed several ways to lose text or metadata. Known
defects are fixed as they are found instead of being collected as issues.

## Next: v0.10.0-alpha.1

- [ ] Hands-on checks (next section): what the automated run of the packaged
  app on 2026-12-23 could not cover.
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

Already seen working on 2026-12-23 in packaged debug builds:

- macOS: starting in all four themes, following a rename, the message about
  damaged settings, and quitting from outside the app, also with a question
  open.
- Windows, with real key presses on a GitHub runner: the menu shortcuts,
  closing right after typing and restoring, following a rename and saving
  after it, search matches in all four themes, and the questions about
  read-only files, mixed line endings, and damaged settings.

- [ ] Log out of macOS with unsaved text; after logging in, it is there.
- [ ] Make the settings folder read-only, type, and quit: one question
  appears, and Cancel keeps the app open.
- [ ] Save a file with undecodable bytes, one changed by another program
  (also right after a relaunch), and a hard link: the questions are clear.
- [ ] macOS: Finder tags survive a save.
- [ ] macOS: the menu shortcuts and searching (nothing typed there yet).
- [ ] Quit with the window minimized or hidden, and with an open or save
  dialog showing.
- [ ] VoiceOver or Narrator reads dialogs, tabs, and menus sensibly.
- [ ] Trim on save behaves as described in
  [docs/features.md](docs/features.md), and Replace in Selection changes only
  the selected text.
- [ ] macOS: a second launch (`open -n`, or opening a file) focuses the
  running window, also with two user accounts.
- [ ] Window size and position are restored, files open from Finder and
  Explorer, and Reveal in Finder / Explorer shows the file.

## After that

1. **Use it daily** for two to four weeks and fix what gets in the way
   (DIRECTION.md §4: build, use, triage).
2. **Decisions for the user:** Windows signing (DIRECTION.md §3/D2), which
   also decides whether winget makes sense, and a Homebrew cask (§3/D4).
3. **The next feature cycle** comes from what daily use shows, not from this
   list. Of the candidates in DIRECTION.md §6, multi-window is the largest and
   needs a design conversation first.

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
