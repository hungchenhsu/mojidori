# Mojidori

[繁體中文](README.zh-TW.md)

A fast, lightweight, open-source text editor. Mac-first, cross-platform, encoding-first.

<!-- TODO(owner): screenshots — light/dark, encoding menu, large-file mode -->

## Why

Opening a text file should be instant. Legacy encodings should just work. And the app should feel native on your platform — not like something ported from somewhere else.

The name means "letter bird" (文字鳥). Mojidori is built around three promises:

- **Instant.** Cold start to editing in well under a second. Opening a text file is faster than launching an IDE.
- **Encoding-first.** Reliable detection and explicit, lossless conversion for UTF-8 (with or without BOM), UTF-16, Big5, Shift_JIS, GB18030 and more. No mojibake, no silent corruption. Line endings (LF, CRLF, and mixed) are detected, displayed, and convertible.
- **Native feel.** Platform-correct menus, shortcuts, and behaviors on macOS and Windows. Not a lowest-common-denominator UI.

## Who it's for

Anyone who needs a dependable everyday editor for text files, logs, CSV exports, config files, and quick code edits — especially in environments where legacy encodings (Big5, Shift_JIS, GB18030) are still a daily reality.

## Status

🚧 **Pre-1.0, alpha, actively developed.** Several feature cycles beyond the original MVP have shipped. See [ROADMAP.md](ROADMAP.md) for what's next and the explicit non-goals, and [Install](#install) below for the current builds.

What's there today:

- Multi-tab editing with session restore (reopened files, cursor position, window size) and hot exit — unsaved buffers, including untitled tabs, are backed up continuously and restored on launch
- Encoding-first core: automatic detection (BOM + statistical) plus explicit reopen/convert across 26 curated encodings (UTF-8, UTF-16, Big5, Shift_JIS, GB18030, the windows-125x/ISO-8859/KOI8 families, and more — [which ones detect automatically](docs/encoding-detection.md)); decode errors are always surfaced, never silently rendered as mojibake
- A mojibake repair wizard, side-by-side encoding preview, and byte-fidelity handling on save — untouched bytes stay untouched, and unavoidable drift is disclosed before it happens rather than left silent
- Batch encoding and line-ending conversion, and find/replace across whole folders (both regex-capable), each with a dry-run preview before anything is written
- Large-file mode: files over 10 MB open instantly as a read-only view that loads as you scroll, with go-to-line, bookmarks, whole-file replace, and encoding conversion that reach beyond the loaded part (Find searches only the loaded part for now)
- Character-level trust tools: a codepoint/byte inspector, invisible and ambiguous character highlighting, and Unicode normalization (NFC/NFD) that checks representability before it touches a byte
- Everyday editing comfort: multi-cursor, code folding, indent guides and detection, line operations (sort/unique/trim/case/move/duplicate), regex find/replace, and tab drag-to-reorder
- Native platform integration on macOS and Windows (menus, shortcuts, file associations), light/dark/eye-friendly themes, and a UI available in English, Traditional Chinese, Japanese, and Simplified Chinese

For a full walkthrough of every encoding and large-file feature — menu paths, shortcuts, and behavior boundaries — see [docs/features.md](docs/features.md).

## Platform support

| Platform | Tier | Notes |
|---|---|---|
| macOS | 1 | Primary development target |
| Windows | 1 | Full support intended; CI-verified |
| Linux | 2 | Best effort; issues welcome |

## Tech stack

- **Shell:** [Tauri 2](https://tauri.app/) — small binaries, native WebView, no bundled browser engine
- **Core:** Rust — file I/O, encoding detection/conversion ([encoding_rs](https://github.com/hsivonen/encoding_rs) + [chardetng](https://github.com/hsivonen/chardetng)), search backend
- **Editor surface:** [CodeMirror 6](https://codemirror.net/) — kept behind a thin interface so it stays swappable

See [ARCHITECTURE.md](ARCHITECTURE.md) for the full picture.

## Install

Mojidori ships as pre-release builds on [GitHub Releases](https://github.com/hungchenhsu/mojidori/releases) — there is no stable 1.0 yet, and things can change between alphas.

Download the build for your platform from the latest release's Assets — macOS: `.dmg` (pick `aarch64` for Apple Silicon or `x64` for Intel); Windows: `.msi` or `.exe`. To build from source instead, see [Development](#development) below.

- **macOS:** builds are signed and notarized, so they open normally.
- **Windows:** builds are not code-signed yet, so SmartScreen shows "Windows protected your PC". Click **More info**, then **Run anyway**.

Mojidori checks for updates at startup and through **Check for Updates…** in the menu, and installs one only after you confirm. It sends no telemetry.

## Development

Prerequisites: [Node.js](https://nodejs.org/) ≥ 20, [Rust](https://rustup.rs/) (stable), plus the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS. Full platform-specific setup notes live in [docs/dev-setup.md](docs/dev-setup.md).

```sh
npm install
npm run build          # required once before any cargo command (tauri::generate_context! needs dist/)
npm run tauri dev      # run the app in development mode
npm run tauri build    # produce a release bundle
```

Tests:

```sh
npm test                     # frontend unit tests (vitest)
cd src-tauri && cargo test   # Rust core tests
```

## Contributing

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md). Please read the licensing policy there before submitting code. Report security issues privately, as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
