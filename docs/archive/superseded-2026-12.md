# Superseded documentation

Moved here on 2026-12-24, verbatim, apart from heading levels and link targets:
the settled parts of [DIRECTION.md](../../DIRECTION.md), then the early design
notes of the [rename probe](../rename-handle-probe.md). Those documents have
what still applies. Several statements below were already out of date when they
were moved.

## §3/D1, official name

**D1 — Official name**

**Status: DECIDED (2026-07-23).** The product's official name is
**Mojidori**; domain, npm, and crates.io placeholders were claimed. The
process and constraints below are kept for the record.

**Blocks:** going public (D3), distribution (D4), signing identifiers (D2
partially — bundle ID should be final before certificates are issued).

**Constraints:**

- Must not collide with the existing ActivityPub blogging platform named
  Plume (joinplu.me) or any other active software product in an adjacent
  category.
- Works in both English and Traditional Chinese contexts; easy to say,
  spell, and search for.
- Availability needed: GitHub org/repo name, a domain (.app or .dev is
  fine), and ideally the name is clean on crates.io/npm even if unused.
- No trademark conflicts in the editor/developer-tool space (a
  common-law-level search is enough at this scale; full trademark
  registration is optional and deferred).

**Process:**

1. Generate 15–20 candidates (themes that have worked in discussion:
   lightness/feathers, speed, clarity/text, CJK-friendly words).
2. For each survivor of a taste filter, run the availability checklist:
   GitHub search, crates.io, npm, a general web search, domain lookup.
   Record results in a table — **never assert availability without an
   actual lookup; unverified entries are marked "unchecked".**
3. Present a shortlist of 3 with evidence; user picks.
4. After the pick: rename the GitHub repo (old URLs redirect
   automatically), update `productName`/window titles, and change the
   bundle identifier. **Bundle-ID change consequence:** config dir,
   window-state, session store, and file associations key off the
   identifier — existing installs (currently just the developer's own
   machines) will appear to reset. Ship a one-time config-migration step
   or accept the reset explicitly in the release notes; do not let it
   silently discard hot-exit backups.

**Fallback:** if every good candidate is taken, prefer a two-word or
coined name over shipping as "Plume". Shipping under the codename is a
last resort and requires an explicit user sign-off on the collision risk.

## §3/D2, signing and updates

**D2 — Signing, notarization, and auto-update**

**Blocks:** frictionless installs, auto-update, serious distribution.

Three independent pieces, cheapest first:

1. **Updater keys (no cost, do first).** `tauri-plugin-updater` uses its
   own minisign keypair, independent of OS code signing. Generate the
   keypair, store the private key in a GitHub Actions secret **and** an
   offline backup the user controls, embed the public key in
   `tauri.conf.json`. Losing the private key strands every installed copy
   on its current version — treat the backup as a hard requirement, not a
   nicety.
2. **macOS (user's primary platform).** Apple Developer Program
   (US$99/year) → Developer ID Application certificate → `codesign` +
   `notarytool` wired into the release workflow via GitHub secrets.
   Without it, users must right-click-open or `xattr -cr` the app —
   tolerable for private alpha, unacceptable for public release.
3. **Windows.** Recommended path: Azure Trusted Signing (subscription,
   ~US$10/month, requires identity validation) — it gives SmartScreen
   reputation without the classic OV-cert reputation grind. Alternatives:
   OV certificate (~US$100–300/year, SmartScreen warnings persist until
   reputation accrues) or shipping unsigned with documented warnings.
   Decide when D3 is in sight; not needed during private testing.

**Recommended sequencing:** updater keys → auto-update feature behind them
→ macOS signing → (at public release) Windows signing.

**Status (release/feed verified 2026-10-03):** steps 1–2 implemented in
the v0.8 cycle (PRs #307–#312) — updater keys, the signed/notarized
macOS pipeline, and `tauri-plugin-updater` are in the codebase. Both
`v0.8.0-alpha.1` and `v0.9.0-alpha.1` were published on 2026-07-28;
the rolling `updater` feed is available and serves `0.9.0` (§2).
The earlier missing-feed condition behind #330 is historical; feed
availability alone does not prove a successful installed-client update.
The feed workflow (`.github/workflows/updater-json.yml`) runs on
`release: published`; #343 added serialization and monotonic version
selection in PR #361. Tags cut before that fix still contain the older
workflow, so re-publishing those tags does not gain the new protection.
Future publication remains user-held. Step 3 (Windows signing) remains
undecided; Windows builds ship unsigned for now.

## §3/D3, going public

**D3 — Going public**

**Status: entered early by explicit user decision (2026-07-15).** The
repo is public; the original preconditions below are kept for the
record but are now **post-publication work items**, not gates:

1. D1 decided and applied — **resolved 2026-07-23** (Mojidori is the
   official name; README updated accordingly, and the interim "Plume is
   a working codename" notice referenced below has been retired).
2. Repo hygiene sweep — archive material relocated out of the repo
   (2026-07-15); README rewritten with an Install section and accuracy
   pass (v0.5 H1); screenshots still pending.
3. macOS signing — **done** (D2, shipped in the v0.8 cycle,
   2026-07-23: signed + notarized release pipeline). Windows signing
   remains undecided (D2), not required for this item.
4. A tagged build in daily use — ongoing (alpha pre-releases are
   published; the §7 versioning policy's original "first public tag is
   v0.1.0-beta.1" plan was overtaken by events: the repo went public
   mid-alpha, so alpha tags are public and the beta designation now
   simply marks the first signed build).

Publishing remains deliberately quiet-first; loud marketing is a
separate, later user decision.

## §4, phases P0 to P2

**P0 — Field testing (exited 2026-07-10 by user instruction)**

- **Entry:** alpha.7 installed on the user's machines. (Done.)
- **Work:** use the editor for real daily tasks. Every friction point,
  bug, or wish becomes a GitHub issue immediately, labeled `bug` /
  `friction` / `idea` — unfiltered, low ceremony. Working sessions during
  P0 do **not** invent features; they fix reported bugs and keep CI/deps
  healthy (§7).
- **Exit:** any of — (a) 2–4 weeks of real use accumulated, (b) ≥10
  issues triaged, or (c) the user declares the phase done. Exit produces
  a triage: issues sorted into "fix now", "v0.2 backlog" (§6), "won't
  fix" — this triage, with the user, is what creates the next ROADMAP.

**P1 — Identity and update infrastructure**

- **Entry:** P0 exit; user ready to spend on D2.
- **Work:** D1 naming process; updater keys + auto-update implementation
  (update check on launch + manual "Check for Updates" menu item,
  never auto-install without consent); macOS signing + notarization in
  CI; rename/bundle-ID migration.
- **Exit:** a signed, notarized, auto-updating macOS build under the
  final name that the user has installed via a normal double-click.

**P2 — Public release**

- **Entry:** P1 exit.
- **Work:** D3 checklist; README/screenshots; `v0.1.0-beta.1`; Homebrew
  cask; Windows signing decision + winget if signed.
- **Exit:** repo public, beta tagged, at least one distribution channel
  beyond GitHub Releases live.

## §5/S4, S5, and S7

**S4 — Naming candidates all collide (D1).** Move to coined/two-word
names. Do not ship publicly as "Plume" without explicit user sign-off.

**S5 — User declines signing costs (D2).** Ship unsigned with honest
install instructions (right-click-open on macOS; SmartScreen "More info →
Run anyway" on Windows) documented in the README. Auto-update via updater
keys still works unsigned. Revisit when adoption justifies the spend.

## §5/S7

**S7 — (retired 2026-07-10.)** The `time`/cookie pin this scenario
tracked was resolved and removed; `time` floats normally. Number kept so
S8+ references stay stable.

## §6, tier 1

**Tier 1 — safe for any competent session (small, testable, no design debate)**

*All six promoted into ROADMAP.md on 2026-07-10 (user approval).*

| Candidate | Why it fits | Acceptance sketch |
| --- | --- | --- |
| Show invisibles toggle (spaces / tabs / EOL marks) | Encoding-first identity: seeing what's really in the file | View-menu toggle, persisted pref; CM6 built-in highlighters; both platforms |
| Hex/bytes preview for undecodable files | Turns decode-error surfacing into a diagnosis tool | Read-only bytes view offered from the decode-warning UI; Rust supplies hex dump; no editing |
| Per-extension default encoding | Users with legacy-encoding workflows have per-filetype habits | Prefs table ext→encoding; detection still wins when confident; round-trip tests |
| Find/replace history | Daily-driver ergonomics | Per-session or persisted history dropdown; vitest for the store |
| Startup-time budget test | Pillar 2 needs a regression guard | Scripted cold-start measurement; CI-friendly threshold or at least a tracked number |
| Encoding-detection diagnostics ("why was this detected as X?") | Trust through transparency | Status-bar popup shows the evidence behind the detection (BOM found, chardetng verdict) |

## §6, tier 2, shipped

- **UI i18n** — *promoted 2026-07-10* (zh-TW first; resolved: no runtime
  dependency, lightweight typed dictionary module; covers native menus).
- **Custom themes / theme import** — *promoted 2026-07-10 as built-in
  themes only*, capped at a few good built-ins + CSS variables; no
  import.

## §6, tier 3, shipped

- **Auto-update** — *implemented in the v0.8 cycle*
  (`tauri-plugin-updater`, silent startup check + manual "Check for
  Updates"); no longer blocked on D2 step 1. The published update feed
  serves `0.9.0` as verified on 2026-10-03 (§2, §3/D2); installed-client
  update acceptance remains a separate check.

## §6, graduated

**Graduated (done, kept for reference)**

Everything in the completed-cycle records
([docs/archive/roadmap-completed-cycles.md](roadmap-completed-cycles.md)):
MVP, large-file phases 1–2c, find-in-files with regex, hot exit, atomic
saves, session/cursor/window persistence, printing, zoom, word wrap.

## §7, versioning

**Versioning.** `v0.1.0-alpha.N` while private; first public tag is
`v0.1.0-beta.1`; `v0.1.0` stable when beta feedback settles; then semver
minor per feature cycle (`v0.2.0`, …); `v1.0.0` per the P4 criteria.
Breaking config-format changes bump minor at least and must migrate, not
discard, user state.

## §2, current state

- **Repo is PUBLIC by explicit user decision (2026-07-15)**: the user
  confirmed the earlier visibility flip was deliberate (public repos get
  free Actions CI, and "it's about time"), overriding the original
  keep-private-until-named gate. Consequence: D3 is now *partially*
  entered out of order — D1 naming resolved 2026-07-23 (see §3/D1) and
  macOS signing shipped in the v0.8 cycle (see §3/D2); the archive
  purge and README pass are done too. The remaining hygiene item is
  Windows signing, still undecided (§3/D2), outstanding
  **post-publication** work tracked in §3/D3. The positioning red
  lines (§5-S13) apply with full force now that every file is
  outward-facing. Actions billing on the account remains unfixed but
  moot while public.
- Contributor onboarding docs live in `docs/dev-setup.md` (macOS +
  Windows); pre-release tagging is delegated to the agent (final
  releases remain user-gated).
- Open decision gates: signing/updates (D2) — partially resolved in
  the v0.8 cycle (macOS signing + notarization + auto-update pipeline
  shipped; Windows signing still undecided, see §3/D2), distribution
  (D4) — see §3. D1 (naming) resolved 2026-07-23 (Mojidori) — see
  §3/D1. D3 (going public) was entered early by user decision on
  2026-07-15; its remaining items are post-publication work, not a
  gate (§3/D3).

## Rename probe, design notes from before the implementation

The retained-handle experiment is rejected as a general cross-platform fix.
Its successful cases prove only a limited path-discovery primitive. A correct
fix still needs:

1. A watch strategy that notices a rename and rearms after relocation,
   including changes to a containing directory. The old file watch alone
   stops reporting writes to the new location (the earlier #280 probe).
2. Document ID and watch-generation checks so delayed events cannot retarget
   a closed/reopened tab or overwrite a newer Save As result.
3. Serialization with save/reload, including refreshing the retained handle
   after Mojidori's atomic save replaces the underlying file.
4. An explicit hard-link/symlink policy. Equal file IDs prove object identity,
   not the user's preferred path. Do not silently canonicalize aliases.
5. Stale-file protection even after a candidate passes this probe. Another
   process can change the namespace immediately afterward; a verified path
   is not a race-free authorization to write or bypass the overwrite prompt.
6. Conservative fallback when path or identity APIs are unavailable, and
   tests of the complete rename → watch → reload/save state transitions.

Future investigations should prefer short-lived identity queries on actual
rename-event candidates, with conservative ambiguity rejection, over holding
handles indefinitely or pairing events purely by arrival order. Cross-directory
and ancestor moves remain explicit design problems, not solved by this probe.
