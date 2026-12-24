# Direction

This is the strategic charter for the project. [ROADMAP.md](ROADMAP.md) is
the execution queue (what is being built right now); this document is
everything above it: where the product is going, which decisions are still
open, what to do when circumstances change, and how any future working
session — human or agent, regardless of capability — should pick up the
work. When this document and reality diverge, update this document in the
same PR that changes course.

Last full review: 2026-07-18; settled and outdated parts removed 2026-12-24.

---

## 1. Mission and positioning

**One sentence:** a small, fast, native-feeling text editor whose core
competence is handling text encodings — especially East Asian legacy
encodings — more reliably than anything else in its class.

**The three pillars (in priority order):**

1. **Never corrupt or misrepresent user text.** Encoding detection,
   decode-error surfacing, round-trip fidelity (encoding + BOM + line
   endings), atomic saves, hot exit. Data integrity is this project's
   equivalent of payment-system correctness.
2. **Instant.** Cold start faster than any IDE; opening a file feels
   immediate; huge files don't lock the UI.
3. **Native on each platform.** macOS feels like a Mac app, Windows feels
   like a Windows app. Platform-correct, not platform-neutral.

**Who it is for:** people who routinely touch files that modern
Unicode-only tooling mangles — Big5 / Shift_JIS / GB18030 documents, mixed
line endings, BOM-sensitive files — plus anyone who wants a quick,
trustworthy scratchpad-and-log-viewer that opens instantly.

**What differentiates it:** every mainstream editor treats legacy encodings
as an afterthought. Here they are the identity. Feature decisions should be
tested against the question: *does this make the editor more trustworthy or
faster for text files, or is it IDE creep?*

**Branding note:** the product is called **Mojidori**. "Plume" was its codename
until 2026-07-23; do not use it in new outward-facing material.

## 2. Current state (verified 2026-12-23)

- The newest published release is
  [`v0.9.0-alpha.1`](https://github.com/hungchenhsu/mojidori/releases/tag/v0.9.0-alpha.1)
  (2026-07-28), and the rolling
  [`updater` release](https://github.com/hungchenhsu/mojidori/releases/tag/updater)
  offers version `0.9.0`. Nobody has verified the update of an installed
  copy yet. Publishing needs the user's confirmation (§7).
- `main` has several months of unreleased work (CHANGELOG.md, "Unreleased").
  ROADMAP.md lists what stands between it and `v0.10.0-alpha.1`.
- What each cycle and pass delivered is in
  [docs/archive/roadmap-completed-cycles.md](docs/archive/roadmap-completed-cycles.md).
- The repository has been public since 2026-07-15, by explicit user decision.
  Every file is outward-facing, so the positioning rules (§5-S13) apply to all
  of them.
- Pre-release tags and draft releases are delegated to the agent; publishing is
  not.
- Open decisions: Windows signing (§3/D2) and distribution (§3/D4).
- Known operational constraints and dead ends live in
  [.claude/judgment-overlay.md](.claude/judgment-overlay.md); hard
  architectural constraints in [ARCHITECTURE.md](ARCHITECTURE.md).

## 3. Decision gates

Product-level decisions. All of them are **user decisions**: a working session
prepares the material and proposes, but never decides. The full text of the
settled ones is in
[docs/archive/superseded-2026-12.md](docs/archive/superseded-2026-12.md).

### D1 — Official name

**Decided 2026-07-23: Mojidori.**

### D2 — Signing, notarization, and auto-update

**Done:** the updater keys, macOS signing and notarization, and the update
check in the app. The private updater key also needs an offline backup that
the user controls: losing it strands every installed copy on its version.
Release tags from before the 2026-09 fix of the feed's ordering must not be
published again (`.github/workflows/updater-json.yml`).

**Open: Windows signing.** Windows builds ship unsigned, so SmartScreen warns
on every install. Only free routes are considered for now (user decision,
2026-12-24). v0.10 does not wait for a signature, and the README keeps its
instructions. The routes, checked on 2026-12-24:

- **Microsoft Store, as an MSIX package** (recommended). Microsoft signs the
  package, registration is free, and users see no SmartScreen warning. An EXE
  or MSI in the Store must bring its own certificate. Tauri does not build
  MSIX, so this needs a packaging step, a build without the built-in updater,
  and a check that settings, backups, and file associations work inside the
  package. The download on GitHub stays unsigned.
- **SignPath Foundation** or **OSSign.** Free for open-source projects and
  signed with their certificate, so the publisher shown is not us. Both want
  evidence that a project is known or has users, so applying makes sense once
  others use and mention Mojidori. SignPath is the established one; OSSign is
  small and young.

A signature alone does not remove the warning: SmartScreen also waits for a
reputation to build up. Only the Store route avoids it from the start.
Whether a signed Store build beside an unsigned download is enough for 1.0
(§4/P4) is still to be decided.

### D3 — Going public

**Done 2026-07-15**, by explicit user decision. Screenshots for the README are
still missing. Publishing stays quiet; loud marketing is a separate, later user
decision.

### D4 — Distribution channels

Staged; each stage only after the previous is stable. The Microsoft Store is
the exception: it only needs v0.10 to be out, because 1.0 depends on signing.

1. **GitHub Releases** (already working via the tag pipeline) — always the
   canonical source.
2. **Homebrew cask** (macOS) — a pull request to homebrew-cask once there is
   a stable tag.
3. **Microsoft Store** (Windows) — the free way to a signed build (D2).
4. **winget** (Windows) — manifest PR to microsoft/winget-pkgs. Its published
   rules do not ask for a signature; try it with an unsigned installer.
5. **Deliberately skipped for now:** Mac App Store (sandboxing conflicts
   with "open any file anywhere" and file-association UX), Linux repos
   (Tier 2 — the release pipeline builds nothing for Linux; packaging is
   community-welcome, not roadmap).

## 4. Phase plan

Phases gate on decisions and evidence, not dates. Each phase lists entry
criteria, work, and exit criteria. Skipping a gate requires an explicit
user decision recorded in this file.

P0 (field testing), P1 (name, signing, updates), and P2 (public release) are
behind us, apart from what D2 and D4 leave open.

### P3 — feature cycles (current phase; recurring)

- **Entry:** a user-approved backlog (promoted from §6 into ROADMAP.md
  as checkboxes).
- **Work:** normal feature PRs under the existing Definition of Done.
  One coherent item per PR; danger domains get the full treatment
  (§5-S1 discipline even without an incident).
- **Exit:** backlog empty or user pauses again — then a period of daily
  use, with defects fixed right away instead of being filed as issues. This
  build→use→triage loop is the permanent operating rhythm, not a one-off.

### P4 — Sustain / 1.0

- **1.0 criteria:** three months of daily use with zero data-loss
  incidents; signed on both Tier-1 platforms; auto-update proven through
  at least two real update cycles; public issues triaged within a week.
- **Sustain mode work:** dependency cadence (§7), upstream watching
  (Tauri 2.x, CodeMirror 6, encoding_rs, chardetng), community PR review.

## 5. Scenario playbook

What to do when things happen. Each scenario: trigger → response. Future
sessions should scan this list before improvising.

**S1 — A data-loss or corruption bug is found** (save path, hot exit,
encoding round-trip, atomic write). This outranks everything. Freeze
feature work. Branch from the latest release tag, reproduce with a
failing test *first*, fix, add a regression + round-trip test, run the
full verification matrix, ship a hotfix release immediately (user confirms
the publish). It needs a higher app version (`0.N.1`), or installed copies
won't be offered it (§7). Post-mortem sentence goes into the judgment
overlay's dead-ends/danger list.

**S2 — App fails to launch after a change.** Suspect startup-order issues
first (menu construction must stay inside Tauri `setup()`; PathResolver
state ordering). The startup smoke test exists precisely because CI unit
tests cannot catch this class — run it, then bisect with `git bisect` if
needed.

**S3 — Field testing stalls (user isn't reaching for the editor).** That
itself is the finding. Don't push features; run a friction audit instead:
what tool won, for which task, and why (speed? a missing capability? a
default?). The audit's answers — not brainstorming — seed the next
backlog. If the honest answer is "no daily niche", the fallback position
is: keep it as a personal encoding-first utility, skip marketing
ambitions, and keep maintenance cost near zero. That is a valid end state,
not a failure.

**S4, S5 — (retired.)** The name is settled, and signing is covered in D2.

**S6 — Upstream breaking change (Tauri, a Tauri plugin, CodeMirror).**
Policy: patch updates monthly in a routine chore PR; minor updates
quarterly; major updates get a dedicated PR with a full manual pass on
*both* WebViews plus the startup smoke test. If a plugin is abandoned,
prefer vendoring the minimal needed code over adding a new dependency
(bundle size and startup time are features).

**S7 — (retired 2026-07-10.)**

**S8 — CodeMirror hits a wall** (performance, a needed capability, or
maintenance risk). The editor surface is swappable by design: only
`src/editor.ts` and `src/editor-theme.ts` import CodeMirror. Evaluate
alternatives behind that boundary. Writing our own editor engine remains
a hard non-goal regardless of frustration level.

**S9 — Platform-divergence bug** (works on WKWebView, broken on WebView2
or vice versa). Reproduce on the other platform before theorizing; the
usual culprits are clipboard, fonts, IME, and newer CSS. The fix must be
verified on both engines; the release checklist's dual-platform manual
pass exists for this.

**S10 — A similar lightweight editor gains attention.** Do not chase its
feature list. The moat is encoding correctness + startup speed + data
integrity; respond by deepening those (better detection, better
diagnostics, faster cold start), not by widening scope into §9 territory.

**S11 — Working sessions lose access to stronger models.** This document,
[ROADMAP.md](ROADMAP.md), [ARCHITECTURE.md](ARCHITECTURE.md), and the
judgment overlay are the contract that makes weaker sessions safe. Rules
of engagement for a constrained session: (a) read §8 and follow it
literally; (b) prefer small backlog items and bug fixes with
existing test patterns to copy; (c) never touch danger domains (save
path, encoding round-trip, IPC boundary, large-file offsets) without a
failing-test-first workflow and adversarial review; (d) when judgment
runs out, describe the fork in the road to the user instead of
guessing. Shipping nothing is always acceptable; shipping a silent
regression is not.

**S12 — Security advisory affects a dependency** (Tauri CVE, encoding_rs,
etc.). Assess exposure honestly (much of Tauri's attack surface assumes
remote content; this app loads only local assets — but say so with
evidence, not by reflex). Critical + actually-exposed: patch and release
within 48 hours. Not exposed: routine chore PR with the reasoning
recorded in the PR body.

**S13 — Anything outward-facing is about to be written** (README, release
notes, store listings, announcements). Check the positioning constraints
in the project memory/overlay before publishing: no competitor
comparisons naming specific products, and the codename rule (§1). When
in doubt, describe what the product *is*, never what it is *against*.

**S14 — A release must be yanked** (bad build shipped). GitHub Releases:
mark the release as pre-release/draft again or delete the asset, never
delete the git tag (installed updaters may reference it). Publish a
fixed release immediately after; note the yank in the new release's
notes. All of this is Red-tier: user confirms each step.

## 6. Feature backlog (pre-triage)

Candidate pool for future cycles. **Nothing here is committed** — user
triage promotes items into ROADMAP.md.

### Needs a design conversation with the user first

- **Multi-window** (session model, hot-exit interaction, menu focus —
  known to need discussion since 2026-06). In ROADMAP.md under "Later".
- **Autosave-to-disk option** — *declined 2026-07-10* (hot exit already
  protects against loss); revisit only on user request.

### Settled

- **Themes:** a few good built-in ones, no theme import (decided 2026-07-10).
- **Updates** are never installed without the user's consent.
- **Crash reporting / telemetry** — default stance: **none**. "No
  telemetry" is a feature consistent with the trust pillar; revisit only
  if the user explicitly wants opt-in diagnostics.

## 7. Engineering policies

**Versioning.** One minor version per feature cycle, tagged
`v0.N.0-alpha.1`; `v1.0.0` per the P4 criteria. The app itself carries the
plain version (`0.N.0`), so two alphas of the same version never update to each
other. Breaking config-format changes bump minor at least and must migrate, not
discard, user state.

**Release checklist** (every tag, no exceptions):

1. Working tree clean on `main`, CI green, version bumped in
   `tauri.conf.json` + `package.json` + `Cargo.toml` consistently.
2. Full verification matrix green, on CI or locally (the judgment overlay
   §2 table).
3. Tag push → pipeline produces the draft release: a `.dmg` for each Mac
   architecture, an `.exe` and an `.msi` for Windows, and the updater files.
4. Manual smoke on **both** Tier-1 platforms: launch; open a UTF-8, a
   Big5, and a >10 MB file; edit + save + reopen (round-trip intact);
   hot-exit kill-and-restore; check menus and shortcuts.
5. `CHANGELOG.md` updated in the same PR as the version bump: move the
   `Unreleased` entries under the new dated version heading.
6. Release notes written in English, draft reviewed by the user, **user
   confirms publish** (Red tier).
7. Post-release: install from the published artifact once, cold, on the
   primary machine.

**Dependency cadence.** Monthly chore PR: `cargo update` + `npm update`
patch-level; quarterly minor-level; majors per §5-S6. Any dependency
*addition* still requires strong justification (CLAUDE.md hard constraint).

**Quality gates.** The Definition of Done in CLAUDE.md is the floor,
never waived. Additions from hard experience: startup smoke test for
anything touching Tauri setup/menus; round-trip tests for any encoding
behavior; never mix CM6 character offsets with file byte offsets.

**Docs discipline.** ROADMAP checkbox in the same PR as the feature;
this file updated in the same PR as any change of course; lessons and
dead ends go to the judgment overlay, not scattered in commit messages.

## 8. Session handoff protocol

Decision tree for any future working session opening this repo:

1. **Read first:** CLAUDE.md → this file (§2 for state, §4 for the
   current phase) → ROADMAP.md → `.claude/judgment-overlay.md` → the
   project memory index. Do not start work before knowing which phase
   (§4) is active.
2. **Explicit user instruction?** Do that. It overrides phase defaults.
3. **Otherwise, is a phase or decision gate satisfied?** Prepare the
   next phase's proposal for the user — preparation is autonomous,
   decisions are not.
4. **Otherwise, is there an open `bug` issue?** Fix the top one under
   full DoD. A defect found along the way is fixed too, not filed (judgment
   overlay).
5. **Otherwise, routine health:** dependency cadence due (§7)? CI still
   green on a fresh clone?
6. **Otherwise: stop.** Present the open decision list (§3) to the user.
   Do not invent scope: new work enters only as a user-approved backlog
   (§4 P3), or under a delegation the user has explicitly given for the
   work at hand — a past delegation does not carry over to new scope.

And always: commit on feature branches only, write everything in English
(CLAUDE.md, "Language"), danger domains get tests before code.

## 9. Non-goals (permanent)

Restating ROADMAP.md's list because every future feature debate will
brush against it: no plugin system / scripting / macros, no project
panels or workspace management, no integrated terminal / debugger /
LSP intelligence, no FTP/SFTP, no ambition to replace an IDE. Additions
here require rewriting §1 first — if a feature needs the mission
changed to justify it, that is the signal it doesn't belong.
