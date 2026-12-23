# AGENTS.md

This file intentionally contains no rules of its own.

The single source of truth for working in this repo is **[CLAUDE.md](CLAUDE.md)**.
Read it in full before making any change — it routes to every other document
you need.

Do not copy CLAUDE.md content into this file: duplicated copies drift, and a
stale copy here has already caused confusion once. Keep this file as a pointer
only. The review guidelines below are the one exception, because Codex code
review reads only this file.

## Review guidelines

- Report only problems you can reproduce. State the triggering input or state
  and the wrong result. Skip edge cases that real inputs cannot reach.
- **P0/P1:**
  - lost, corrupted, or silently changed user text or files
  - a decode or save error the user is not told about
  - raw bytes crossing the IPC boundary, or disk I/O outside the Rust core
  - byte offsets mixed with CodeMirror offsets
  - a weakened updater signature check, CSP, or IPC permission
  - code copied from a project whose license is incompatible with MIT
  - committed secrets or personal data
- **P2:** real correctness or responsiveness problems with limited impact.
- Do not comment on wording, naming, formatting, or style. On documentation
  changes, flag only contradictions with the code or other documents, and
  broken links.
- From the second round on, review only what new commits change.
- Write reviews in English.
