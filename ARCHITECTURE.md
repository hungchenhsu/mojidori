# Architecture

## Overview

Mojidori is a Tauri 2 application with a strict split between a Rust core and a web-technology UI running in the platform WebView.

```
┌─────────────────────────────────────────────┐
│  Frontend (TypeScript, platform WebView)    │
│                                             │
│  ┌───────────────────────────────────────┐  │
│  │ Editor surface (CodeMirror 6)         │  │
│  │ — kept behind a thin interface,       │  │
│  │   swappable by design                 │  │
│  └───────────────────────────────────────┘  │
│  UI chrome: status bar, dialogs, tabs       │
└──────────────────┬──────────────────────────┘
                   │ Tauri IPC (commands / events)
┌──────────────────┴──────────────────────────┐
│  Core (Rust, src-tauri)                     │
│                                             │
│  • File I/O — all disk access goes here     │
│  • Encoding: detection (BOM + chardetng),   │
│    decode/encode (encoding_rs)              │
│  • Line-ending detection & conversion       │
│  • Large files: paging, line index,         │
│    streaming replace and conversion         │
│  • Search, folder-wide edits, file watcher  │
│  • Session, hot-exit backups, preferences   │
└─────────────────────────────────────────────┘
```

## Principles

1. **The Rust core owns the bytes; the frontend owns the (in-memory) text.**
   All disk reads and writes go through Rust commands. Raw bytes never cross
   the IPC boundary — the core decodes on open and encodes on save. The
   frontend only ever sees LF-normalized Unicode text plus metadata
   (encoding, BOM, original line ending).

2. **The editor surface is replaceable.**
   CodeMirror 6 is the right tool today (small, modular, excellent IME/CJK
   input behavior). It may not be the right tool at 500 MB files. Editor
   integration stays behind a thin module boundary so a future large-file
   view (or a different surface entirely) can be added without rewriting the
   app. We deliberately do **not** write our own editor engine.

3. **Encoding handling is core logic, not UI logic.**
   Detection, decoding, and conversion live in `src-tauri/src/encoding.rs`
   with unit tests. The UI only displays results and forwards user choices
   (e.g. "reopen as Big5"). Statistical detection (chardetng) does not
   cover every encoding the picker offers — see
   [docs/encoding-detection.md](docs/encoding-detection.md) for exactly
   which ones only ever come from a BOM, a per-extension default, or a
   manual reopen, and why.

4. **Platform-correct, not platform-neutral.**
   Menus, shortcuts, and dialogs follow each platform's conventions
   (Cmd-based on macOS, Ctrl-based on Windows). Tauri's `Mod-` key
   abstraction and native menu APIs are used instead of a custom
   lowest-common-denominator layer.

## Document lifecycle

**Open** (`open_document` command):

1. Rust reads raw bytes from disk.
2. BOM sniffing first; otherwise statistical detection via chardetng.
3. Decode via encoding_rs. Decode errors are *reported*, never hidden — the
   UI shows a warning so the user can reopen with an explicit encoding.
4. Line ending classified (LF / CRLF / Mixed), then content normalized to LF
   for the in-memory document.
5. Frontend receives `{ content, encoding, hadBom, malformed, lineEnding }`.

**Save** (`save_document` command):

1. Frontend sends LF-normalized content plus the target encoding, BOM flag,
   and line ending.
2. Rust re-applies the line ending, encodes (UTF-16 handled manually since
   encoding_rs is encode-to-ASCII-compatible only), and writes to disk.
3. Unmappable characters are reported back so the UI can warn before data
   would be silently lost.

## WebView duality

The frontend runs on **WKWebView** (Safari engine) on macOS and **WebView2**
(Chromium) on Windows. These differ in rendering, fonts, clipboard, and CSS
edge cases. Consequences:

- Both platforms are Tier 1 and must be CI-built and manually exercised.
- Avoid bleeding-edge CSS/JS features unless verified on both engines.
- Linux (WebKitGTK) is Tier 2: kept building, not UX-polished.

## Large files

Files over 10 MB open as a read-only
preview cut at a line boundary (saving disabled — writing the slice back
would destroy the file); Rust-side chunk paging plus a bidirectional
sliding window (bounded at 8 chunks ≈ 16 MB) moves through the whole
file; a line-offset index backs go-to-line and bookmarks beyond the
loaded window; and whole-file edits on huge files run as streaming Rust
passes (find/replace, encoding conversion) with atomic temp-and-rename
commits. Still not a custom editor engine — CodeMirror only ever sees
the loaded window.

## Repository layout

The main modules; most files start with a comment that explains them.

```
index.html                 Single-page UI shell
src/                       Frontend (TypeScript, no framework)
  main.ts                  Wiring: tabs, flows, menu events, startup
  editor.ts                The only module that wraps the CodeMirror view
  editor-theme.ts          CodeMirror theme
  editor-phrases.ts        CodeMirror's own texts, translated
  replacescope.ts          Replace in Selection
  ipc.ts                   Typed wrappers for the Rust commands
  i18n.ts                  The interface text, in four languages
  tabs.ts                  Tab store and tab bar
  statusbar.ts             Status bar
  savemutex.ts, asyncguard.ts, savecompletion.ts, saveecho.ts
                           Order and identity checks around save and reload
  chunkwindow.ts, chunkguard.ts, chunkpolicy.ts
                           The sliding window over large files
  backuppipeline.ts, backupflush.ts, sessionpersist.ts
                           Hot-exit backups and the session
src-tauri/src/             Rust core and Tauri shell
  lib.rs                   Commands (open, save, …) and the run loop
  encoding.rs              Detection, decoding, encoding, line endings
  mojibake.rs              Mojibake detection and repair
  fsguard.rs, filemeta.rs, pending_writes.rs, leftovers.rs
                           Atomic saves and file metadata
  chunk.rs, lineindex.rs   Paging and go-to-line in large files
  streamcodec.rs, streamreplace.rs, streamconvert.rs
                           Whole-file edits without loading the file
  folderwalk.rs, search.rs, replaceinfiles.rs, batch.rs
                           Folder-wide search, replace, and conversion
  watcher.rs, renames.rs   Changes made by other programs
  backup.rs, session.rs, prefs.rs, recent.rs, store.rs, migrate.rs
                           The app's own data
  menu.rs                  Native menus, in four languages
  quit.rs, terminate_macos.rs, singleinstance_macos.rs
                           Quitting, and one running instance
src-tauri/tauri.conf.json  Window, bundle, CSP, updater, file associations
src-tauri/capabilities/    IPC permission scopes
scripts/                   Benchmarks and the updater feed
dev/                       Browser harness for looking at the UI
```
