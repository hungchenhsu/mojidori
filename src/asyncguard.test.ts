import { describe, expect, it } from "vitest";
import { fingerprintsEqual, mustDefer, type LockOwner } from "./savemutex";
import {
  captureIdentity,
  reloadEncodingFor,
  validateIdentity,
  type GuardIdentity,
} from "./asyncguard";
import { planNormalization, type NormalizeForm } from "./normalize";
import { createBackupPipeline, type BackupPipeline } from "./backuppipeline";

describe("captureIdentity", () => {
  it("copies id and revision as of the call", () => {
    const doc = { id: 7, revision: 42 };
    expect(captureIdentity(doc)).toEqual({ id: 7, revision: 42 });
  });

  it("returns an independent snapshot — mutating doc afterward doesn't change it", () => {
    const doc = { id: 7, revision: 42 };
    const snapshot = captureIdentity(doc);
    doc.revision = 43;
    expect(snapshot.revision).toBe(42);
  });
});

describe("validateIdentity — full branch table", () => {
  const captured: GuardIdentity = { id: 1, revision: 5 };

  it("apply: same doc, same revision, still open", () => {
    expect(validateIdentity(captured, { id: 1, revision: 5 }, true)).toBe("apply");
  });

  it("closed: stillOpen is false, regardless of id/revision match", () => {
    expect(validateIdentity(captured, { id: 1, revision: 5 }, false)).toBe("closed");
  });

  it("closed: id no longer matches (defensive — a caller re-deriving `current` from a fresh lookup instead of the captured object)", () => {
    expect(validateIdentity(captured, { id: 2, revision: 5 }, true)).toBe("closed");
  });

  it("edited: still open, same id, but revision moved", () => {
    expect(validateIdentity(captured, { id: 1, revision: 6 }, true)).toBe("edited");
  });

  it("closed takes priority over edited when both conditions independently hold", () => {
    expect(validateIdentity(captured, { id: 2, revision: 999 }, false)).toBe("closed");
  });
});

describe("reloadEncodingFor — full branch table (issue #161)", () => {
  it("no speculative window: falls back to doc.encoding, unchanged from every reload path's pre-#161 behavior", () => {
    expect(
      reloadEncodingFor({ encoding: "UTF-8", speculativeEncoding: null }),
    ).toBe("UTF-8");
    expect(
      reloadEncodingFor({ encoding: "Big5", speculativeEncoding: null }),
    ).toBe("Big5");
  });

  it("a Save with Encoding speculative window is open: returns the protected original, not the not-yet-written doc.encoding", () => {
    expect(
      reloadEncodingFor({
        encoding: "UTF-8", // the speculative target Save with Encoding applied
        speculativeEncoding: { encoding: "Big5" }, // the protected original
      }),
    ).toBe("Big5");
  });

  it("the speculative original can equal the current doc.encoding (no-op mutation, e.g. re-picking the same encoding+BOM combination) without changing the result", () => {
    expect(
      reloadEncodingFor({
        encoding: "UTF-8",
        speculativeEncoding: { encoding: "UTF-8" },
      }),
    ).toBe("UTF-8");
  });
});

// ---------------------------------------------------------------------------
// main.ts-shaped simulation for reloadFromDisk/reopenWithEncoding's own
// IPC-await guard (issue #159) and reopenWithEncoding's entry into the
// save/reload lock (issue #169). Same technique as savemutex.test.ts
// (issue #124) and chunkguard.test.ts (issue #120): main.ts itself has no
// *.test.ts (see savecompletion.ts's header comment) — this harness
// mirrors its planned control flow closely enough to reproduce each
// race, wired to the real captureIdentity/validateIdentity (this module)
// and the real mustDefer/fingerprintsEqual (savemutex.ts) rather than
// reimplementing their logic independently. The save/reload *mutex*
// interplay itself (drainLock, pendingReload, double-save coalescing) is
// already exhaustively covered by savemutex.test.ts; this harness only
// adds the minimum save stand-in needed for issue #169's
// reopen-vs-save-in-flight scenario, and otherwise isolates the identity
// guard these two flows gained.

interface DocState {
  id: number;
  path: string;
  revision: number;
  dirty: boolean;
  backupName: string | null;
  fingerprint: unknown;
  buffer: string;
  encoding: string;
  saveReloadInFlight: LockOwner;
}

interface OpenedFixture {
  content: string;
  fingerprint: unknown;
  encoding: string;
}

function makeDocState(overrides: Partial<DocState> = {}): DocState {
  return {
    id: 1,
    path: "/doc.txt",
    revision: 0,
    dirty: false,
    backupName: null,
    fingerprint: "fp-0",
    buffer: "original",
    encoding: "UTF-8",
    saveReloadInFlight: null,
    ...overrides,
  };
}

/** Mirrors backup.ts's dropBackup for this simulation — same
 *  observable-only stand-in savemutex.test.ts already uses. */
function dropBackupSim(doc: DocState): void {
  doc.backupName = null;
}

/** Mirrors applyOpenedForReload/applyOpenedForReopen's shared shape:
 *  unconditional state replacement once something upstream has already
 *  decided it's safe to apply. */
function applyOpened(doc: DocState, opened: OpenedFixture): void {
  doc.dirty = false;
  dropBackupSim(doc);
  doc.revision += 1;
  doc.fingerprint = opened.fingerprint;
  doc.buffer = opened.content;
  doc.encoding = opened.encoding;
}

async function withLock(
  doc: DocState,
  owner: Exclude<LockOwner, null>,
  body: () => Promise<void>,
): Promise<void> {
  doc.saveReloadInFlight = owner;
  try {
    await body();
  } finally {
    doc.saveReloadInFlight = null;
  }
}

/** Hooks a test injects to observe/drive the shared discard-confirm
 *  dialog — defaults throw so a test that reaches it without expecting to
 *  fails loudly instead of silently resolving one way or the other (same
 *  convention as savemutex.test.ts's HarnessOptions.confirmReload). */
interface DialogHooks {
  confirmDiscard?: () => Promise<boolean>;
}

function createHarness(doc: DocState, hooks: DialogHooks = {}) {
  const tabs: DocState[] = [doc];
  const confirmDiscard =
    hooks.confirmDiscard ??
    (() => {
      throw new Error(
        "reached the discard-confirm dialog but the test injected no confirmDiscard",
      );
    });
  const calls = { busyNotices: 0, reevaluateReload: 0, reevaluateReopen: 0 };
  // Mirrors main.ts's module-level reloadPrompts Set (one-dialog-per-path
  // guard) — scoped per-harness here instead of module-level, since this
  // harness only ever manages a single doc/path and each test wants its
  // own isolated state, unlike the real app's single shared instance
  // across every open tab. Only reevaluateReload's dirty branch below
  // consults it; this harness has no handleExternalChange equivalent to
  // race it against, so the only interaction under test is a recursive
  // reevaluateReload round (via fetchAndApplyGuarded's "edited" verdict)
  // finding this path already marked by an outer round (issue #223's
  // named test gap).
  const reloadPrompts = new Set<string>();

  async function notifyBusy(): Promise<void> {
    calls.busyNotices += 1;
  }

  /** Mirrors main.ts's fetchAndApplyGuarded (issue #209): the shared guard
   *  reevaluateReload/reevaluateReopen's own post-confirm fetch goes
   *  through, instead of applying that fetch's result unconditionally.
   *  'closed' discards outright; 'edited' hands back to the caller's own
   *  re-evaluation function (called again from the top, not patched in
   *  place — see main.ts's fetchAndApplyGuarded doc comment for why);
   *  'apply' is the untouched fast path. */
  async function fetchAndApplyGuarded(
    fetchOpen: () => Promise<OpenedFixture>,
    onEdited: () => Promise<void>,
  ): Promise<void> {
    const guard = captureIdentity(doc);
    const opened = await fetchOpen();
    const verdict = validateIdentity(guard, doc, tabs.includes(doc));
    if (verdict === "closed") return;
    if (verdict === "edited") {
      await onEdited();
      return;
    }
    applyOpened(doc, opened);
  }

  // --- reload (issue #159) -------------------------------------------
  /** Drained/in-place re-validation, shared shape with main.ts's
   *  reevaluateReload: re-fetches fresh (never trusts the pre-await
   *  snapshot) and only re-asks the user when the doc is actually dirty
   *  right now — a spurious wake (fingerprint unchanged) is a silent
   *  no-op, exactly like #124's own reevaluateReload.
   *
   *  This opening fetch is its own await gap too (issue #223): captured
   *  before it starts and validated once it resolves, the same
   *  captureIdentity/validateIdentity contract as fetchAndApplyGuarded
   *  above, applied manually since the decision after this fetch isn't a
   *  plain apply-or-not (it also runs the fingerprint/dirty branching, and
   *  on the dirty branch a dialog plus a second guarded fetch) — not a
   *  shape fetchAndApplyGuarded's synchronous `apply` callback can host.
   *  Only "closed" gets a special case: a same-tab edit ("edited") is
   *  already handled correctly below without one, since the fingerprint/
   *  dirty checks read doc's state fresh, after this await — a keystroke
   *  landing here is already reflected in doc.dirty by the time the dirty
   *  branch runs, routing into its own guarded confirm+re-fetch as usual. */
  async function reevaluateReload(fetchOpen: () => Promise<OpenedFixture>): Promise<void> {
    calls.reevaluateReload += 1;
    const guard = captureIdentity(doc);
    const opened = await fetchOpen();
    if (validateIdentity(guard, doc, tabs.includes(doc)) === "closed") return;
    if (fingerprintsEqual(opened.fingerprint, doc.fingerprint)) return;
    if (doc.dirty) {
      // Mirrors main.ts's one-dialog-per-path guard (reloadPrompts): defer
      // entirely to an already-showing dialog for this path instead of
      // stacking a second one. The delete happens in `finally`, right
      // after this dialog settles and BEFORE the guarded second fetch
      // below even starts — so a recursive round reached through that
      // second fetch's own "edited" verdict never finds a stale leftover
      // entry here (issue #223's named test gap — see the dedicated test
      // below for the scenario this ordering has to survive).
      if (reloadPrompts.has(doc.path)) return;
      reloadPrompts.add(doc.path);
      let reload: boolean;
      try {
        reload = await confirmDiscard();
      } finally {
        reloadPrompts.delete(doc.path);
      }
      if (!reload) return;
      // Guarded (issue #209): this second fetch is its own await gap, same
      // hazard as fetchAndApplyReload's own openDocument call.
      await fetchAndApplyGuarded(fetchOpen, () => reevaluateReload(fetchOpen));
      return;
    }
    applyOpened(doc, opened);
  }

  /** Mirrors fetchAndApplyReload (issue #159): capture identity before the
   *  IPC call, validate after — closed discards outright, edited routes
   *  through the same re-evaluation reevaluateReload already does for the
   *  drained-pending-reload path, apply is the untouched fast path. */
  async function fetchAndApplyReload(fetchOpen: () => Promise<OpenedFixture>): Promise<void> {
    const guard = captureIdentity(doc);
    const opened = await fetchOpen();
    const verdict = validateIdentity(guard, doc, tabs.includes(doc));
    if (verdict === "closed") return;
    if (verdict === "edited") {
      await reevaluateReload(fetchOpen);
      return;
    }
    applyOpened(doc, opened);
  }

  // --- reopen (issue #159 + #169) -------------------------------------
  /** Mirrors reevaluateReopen: unlike reload there's no "did disk actually
   *  change" short-circuit — the user explicitly asked for a re-decode
   *  regardless of disk state — so this only ever re-asks the SAME
   *  discard-confirm reopenWithEncoding's own entry already shows,
   *  re-consulted against doc's CURRENT dirty state, then applies a
   *  SECOND fresh read (the disk/buffer may have moved again while any
   *  dialog here was open). */
  async function reevaluateReopen(fetchOpen: () => Promise<OpenedFixture>): Promise<void> {
    calls.reevaluateReopen += 1;
    if (doc.dirty) {
      const discard = await confirmDiscard();
      if (!discard) return;
    }
    // Guarded (issue #209): this fetch is its own await gap, same hazard as
    // fetchAndApplyReopen's own openDocument call.
    await fetchAndApplyGuarded(fetchOpen, () => reevaluateReopen(fetchOpen));
  }

  /** Mirrors fetchAndApplyReopen (issue #159): same capture/validate shape
   *  as fetchAndApplyReload. */
  async function fetchAndApplyReopen(fetchOpen: () => Promise<OpenedFixture>): Promise<void> {
    const guard = captureIdentity(doc);
    const opened = await fetchOpen();
    const verdict = validateIdentity(guard, doc, tabs.includes(doc));
    if (verdict === "closed") return;
    if (verdict === "edited") {
      await reevaluateReopen(fetchOpen);
      return;
    }
    applyOpened(doc, opened);
  }

  return {
    tabs,
    calls,
    async issueReload(fetchOpen: () => Promise<OpenedFixture>): Promise<void> {
      await withLock(doc, "reload", () => fetchAndApplyReload(fetchOpen));
    },
    /** Mirrors drainLock's reload branch (main.ts): a pending reload,
     *  drained once whatever held the save/reload lock releases it, runs
     *  reevaluateReload directly — no same-tab edit needed first, unlike
     *  issueReload's own route in (which only ever reaches reevaluateReload
     *  via fetchAndApplyReload's "edited" verdict, and a same-tab edit
     *  always sets doc.dirty true). This is the only way this harness can
     *  land reevaluateReload's own opening fetch with doc.dirty still
     *  false — issue #223's clean-doc fast path. */
    async issueDrainedReload(fetchOpen: () => Promise<OpenedFixture>): Promise<void> {
      await withLock(doc, "reload", () => reevaluateReload(fetchOpen));
    },
    /** Mirrors reopenWithEncoding (issue #169): mustDefer-checked at
     *  entry, and again right after the discard-confirm dialog — that
     *  dialog is itself an await gap something else (a watcher-triggered
     *  reload, most plausibly) could grab the lock during, so the
     *  check-then-acquire right before withLock has to be re-verified,
     *  not just asserted once at entry. Deliberately never sets a
     *  pending-reopen slot: blocked-and-notified rather than queued,
     *  since reopen (unlike reload) is always user-initiated — a blunt
     *  "busy, try again" is simpler than a queue and no less honest about
     *  what just happened. */
    async issueReopenWithEncoding(fetchOpen: () => Promise<OpenedFixture>): Promise<void> {
      if (mustDefer({ inFlight: doc.saveReloadInFlight })) {
        await notifyBusy();
        return;
      }
      if (doc.dirty) {
        const discard = await confirmDiscard();
        if (!discard) return;
        if (mustDefer({ inFlight: doc.saveReloadInFlight })) {
          await notifyBusy();
          return;
        }
      }
      await withLock(doc, "reload", () => fetchAndApplyReopen(fetchOpen));
    },
    async issueSave(ipc: () => Promise<void>): Promise<void> {
      await withLock(doc, "save", ipc);
    },
  };
}

/** A promise plus its resolve/reject, exposed for manual settlement — lets
 *  a test hold an openDocument IPC mock open across another synchronous
 *  action (e.g. a same-tab edit) before deciding when it "arrives". Same
 *  shape as savemutex.test.ts / chunkguard.test.ts's helper. */
interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (reason?: unknown) => void;
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("issue #159 — reloadFromDisk's own IPC await races a same-tab edit", () => {
  it("typing during the IPC, then declining the resulting confirm: buffer/dirty/backup/fingerprint all survive untouched", async () => {
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original" });
    let confirmCalls = 0;
    const harness = createHarness(doc, {
      confirmDiscard: () => {
        confirmCalls += 1;
        return Promise.resolve(false);
      },
    });
    const openCall = deferred<OpenedFixture>();

    const reloadPromise = harness.issueReload(() => openCall.promise);

    // User types in the same tab while openDocument's IPC round trip is
    // still in flight — mirrors the editor's onChange handler (main.ts):
    // every keystroke bumps revision unconditionally and sets dirty on
    // the clean->dirty transition.
    doc.revision = 6;
    doc.dirty = true;
    doc.buffer = "original-plus-typing";
    doc.backupName = "bk-typed.txt";

    openCall.resolve({ content: "external-new", fingerprint: "fp-new", encoding: "UTF-8" });
    await reloadPromise;

    expect(confirmCalls).toBe(1);
    expect(doc.buffer).toBe("original-plus-typing");
    expect(doc.dirty).toBe(true);
    expect(doc.backupName).toBe("bk-typed.txt");
    expect(doc.fingerprint).toBe("fp-old");
    expect(doc.revision).toBe(6);
  });

  it("typing during the IPC, then confirming: applies a SECOND fresh read, not the pre-await snapshot", async () => {
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original" });
    const harness = createHarness(doc, { confirmDiscard: () => Promise.resolve(true) });
    const openCall = deferred<OpenedFixture>();
    let fetchCount = 0;
    const fetchOpen = () => {
      fetchCount += 1;
      if (fetchCount === 1) return openCall.promise;
      // The second (post-consent) fetch sees the disk having moved again
      // while the dialog was up — proves the apply isn't reusing the
      // stale first response.
      return Promise.resolve({ content: "external-v2", fingerprint: "fp-v2", encoding: "UTF-8" });
    };

    const reloadPromise = harness.issueReload(fetchOpen);
    doc.revision = 6;
    doc.dirty = true;
    doc.buffer = "original-plus-typing";
    doc.backupName = "bk-typed.txt";
    openCall.resolve({ content: "external-new", fingerprint: "fp-new", encoding: "UTF-8" });
    await reloadPromise;

    expect(doc.buffer).toBe("external-v2");
    expect(doc.fingerprint).toBe("fp-v2");
    expect(doc.dirty).toBe(false);
    expect(doc.backupName).toBeNull();
  });

  it("closing the tab during the IPC discards the result with no mutation at all", async () => {
    const doc = makeDocState({
      revision: 5,
      fingerprint: "fp-old",
      buffer: "original",
      backupName: "bk-1.txt",
    });
    const harness = createHarness(doc);
    const openCall = deferred<OpenedFixture>();

    const reloadPromise = harness.issueReload(() => openCall.promise);
    harness.tabs.length = 0; // tab closed mid-flight — tabs.ts close()'s splice, simulated

    openCall.resolve({ content: "external-new", fingerprint: "fp-new", encoding: "UTF-8" });
    await reloadPromise;

    expect(doc.buffer).toBe("original");
    expect(doc.dirty).toBe(false);
    expect(doc.backupName).toBe("bk-1.txt");
    expect(doc.fingerprint).toBe("fp-old");
    expect(doc.revision).toBe(5);
    expect(harness.calls.reevaluateReload).toBe(0);
  });

  it("control — no edit during the IPC: applies normally with no dialog (zero regression)", async () => {
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original" });
    const harness = createHarness(doc); // no confirmDiscard injected — reaching it would throw
    await harness.issueReload(() =>
      Promise.resolve({ content: "external-new", fingerprint: "fp-new", encoding: "UTF-8" }),
    );
    expect(doc.buffer).toBe("external-new");
    expect(doc.fingerprint).toBe("fp-new");
    expect(doc.dirty).toBe(false);
    expect(doc.revision).toBe(6);
  });
});

describe("issue #159 — reopenWithEncoding's own IPC await races a same-tab edit", () => {
  it("typing during the IPC, then declining the resulting confirm: buffer/dirty/backup/encoding all survive untouched", async () => {
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original", dirty: false });
    let confirmCalls = 0;
    const harness = createHarness(doc, {
      confirmDiscard: () => {
        confirmCalls += 1;
        return Promise.resolve(false);
      },
    });
    const openCall = deferred<OpenedFixture>();

    // doc started clean, so reopenWithEncoding's own entry dirty-check
    // never fired a dialog — the user only types after the IPC is
    // already under way.
    const reopenPromise = harness.issueReopenWithEncoding(() => openCall.promise);
    doc.revision = 6;
    doc.dirty = true;
    doc.buffer = "original-plus-typing";
    doc.backupName = "bk-typed.txt";

    openCall.resolve({ content: "big5-decoded", fingerprint: "fp-new", encoding: "Big5" });
    await reopenPromise;

    expect(confirmCalls).toBe(1);
    expect(doc.buffer).toBe("original-plus-typing");
    expect(doc.dirty).toBe(true);
    expect(doc.backupName).toBe("bk-typed.txt");
    expect(doc.encoding).toBe("UTF-8"); // never switched to the requested encoding
    expect(doc.fingerprint).toBe("fp-old");
  });

  it("typing during the IPC, then confirming: applies a SECOND fresh read with the requested encoding", async () => {
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original", dirty: false });
    const harness = createHarness(doc, { confirmDiscard: () => Promise.resolve(true) });
    const openCall = deferred<OpenedFixture>();
    let fetchCount = 0;
    const fetchOpen = () => {
      fetchCount += 1;
      if (fetchCount === 1) return openCall.promise;
      return Promise.resolve({ content: "big5-v2", fingerprint: "fp-v2", encoding: "Big5" });
    };

    const reopenPromise = harness.issueReopenWithEncoding(fetchOpen);
    doc.revision = 6;
    doc.dirty = true;
    doc.buffer = "original-plus-typing";
    openCall.resolve({ content: "big5-decoded", fingerprint: "fp-new", encoding: "Big5" });
    await reopenPromise;

    expect(doc.buffer).toBe("big5-v2");
    expect(doc.encoding).toBe("Big5");
    expect(doc.dirty).toBe(false);
  });

  it("closing the tab during the IPC discards the result with no mutation at all", async () => {
    const doc = makeDocState({
      revision: 5,
      fingerprint: "fp-old",
      buffer: "original",
      backupName: "bk-1.txt",
    });
    const harness = createHarness(doc);
    const openCall = deferred<OpenedFixture>();

    const reopenPromise = harness.issueReopenWithEncoding(() => openCall.promise);
    harness.tabs.length = 0;

    openCall.resolve({ content: "big5-decoded", fingerprint: "fp-new", encoding: "Big5" });
    await reopenPromise;

    expect(doc.buffer).toBe("original");
    expect(doc.encoding).toBe("UTF-8");
    expect(doc.backupName).toBe("bk-1.txt");
    expect(harness.calls.reevaluateReopen).toBe(0);
  });

  it("control — no edit during the IPC: applies normally with no dialog (zero regression)", async () => {
    const doc = makeDocState({ revision: 5, buffer: "original" });
    const harness = createHarness(doc);
    await harness.issueReopenWithEncoding(() =>
      Promise.resolve({ content: "big5-decoded", fingerprint: "fp-new", encoding: "Big5" }),
    );
    expect(doc.buffer).toBe("big5-decoded");
    expect(doc.encoding).toBe("Big5");
    expect(doc.dirty).toBe(false);
  });
});

describe("issue #169 — reopenWithEncoding defers to an in-flight save instead of racing it", () => {
  it("a save already in flight at entry blocks the reopen with a busy notice — no IPC attempted, no mutation", async () => {
    const doc = makeDocState({ revision: 5, buffer: "original" });
    const harness = createHarness(doc);
    const saveCall = deferred<void>();
    const savePromise = harness.issueSave(() => saveCall.promise);
    expect(doc.saveReloadInFlight).toBe("save");

    await harness.issueReopenWithEncoding(() => {
      throw new Error("reopen's openDocument must never be called while a save is in flight");
    });

    expect(harness.calls.busyNotices).toBe(1);
    expect(doc.buffer).toBe("original");
    expect(doc.saveReloadInFlight).toBe("save"); // unclobbered — still the save's own lock

    saveCall.resolve();
    await savePromise;
  });

  it("a save that grabs the lock while reopen's own discard-confirm dialog is up is also respected, not clobbered", async () => {
    const doc = makeDocState({ revision: 5, buffer: "original", dirty: true });
    const saveCall = deferred<void>();
    let savePromise: Promise<void> | null = null;
    const harness = createHarness(doc, {
      confirmDiscard: async () => {
        // While the user is still looking at reopen's own discard-confirm
        // dialog, something else (a watcher-triggered save-adjacent flow,
        // modeled directly as a save here) starts and takes the per-doc
        // lock.
        savePromise = harness.issueSave(() => saveCall.promise);
        return true;
      },
    });

    await harness.issueReopenWithEncoding(() => {
      throw new Error("reopen's openDocument must never be called once the lock was taken from under it");
    });

    expect(harness.calls.busyNotices).toBe(1);
    expect(doc.saveReloadInFlight).toBe("save"); // still the save's, unclobbered by reopen's withLock

    saveCall.resolve();
    await savePromise;
  });
});

describe("issue #209 — reevaluateReload/reevaluateReopen's own post-confirm fetch races a same-tab edit or a tab close", () => {
  describe("reload", () => {
    it("typing again after confirming discard, while reevaluateReload's own second fetch is in flight: the fresh keystrokes are not clobbered, and a stale/premature read is never applied", async () => {
      const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original" });
      let confirmCalls = 0;
      const harness = createHarness(doc, {
        // Round 1 (inside reevaluateReload, reached via fetchAndApplyReload's
        // own "edited" verdict) agrees to discard; round 2 (the recursive
        // re-evaluation triggered by typing AGAIN during round 1's own
        // guarded second fetch) declines — proving the decline path leaves
        // everything from round 2's typing untouched.
        confirmDiscard: () => {
          confirmCalls += 1;
          return Promise.resolve(confirmCalls === 1);
        },
      });

      const firstOuterFetch = deferred<OpenedFixture>(); // fetchAndApplyReload's own await
      const secondFetch = deferred<OpenedFixture>(); // reevaluateReload's guarded post-confirm fetch
      let fetchCount = 0;
      const fetchOpen = () => {
        fetchCount += 1;
        if (fetchCount === 1) return firstOuterFetch.promise;
        // reevaluateReload's own first (fingerprint-check) fetch, reached
        // via the "edited" verdict above — must mismatch doc.fingerprint
        // ("fp-old") so the dirty-confirm branch fires.
        if (fetchCount === 2) {
          return Promise.resolve({ content: "external-1", fingerprint: "fp-1", encoding: "UTF-8" });
        }
        if (fetchCount === 3) return secondFetch.promise;
        // The recursive reevaluateReload's own first fetch (round 2) — disk
        // still hasn't moved from doc's perspective (still mismatches
        // fp-old), so it re-prompts instead of silently no-oping.
        if (fetchCount === 4) {
          return Promise.resolve({ content: "external-2", fingerprint: "fp-2", encoding: "UTF-8" });
        }
        throw new Error("must not fetch a 5th time — round 2's confirm was declined");
      };

      const reloadPromise = harness.issueReload(fetchOpen);

      // Round 1: user types while fetchAndApplyReload's own outer await is
      // in flight — routes into reevaluateReload via the "edited" verdict.
      doc.revision = 6;
      doc.dirty = true;
      doc.buffer = "typing-1";
      doc.backupName = "bk-1.txt";
      firstOuterFetch.resolve({ content: "stale-outer", fingerprint: "fp-stale", encoding: "UTF-8" });

      await waitUntil(() => fetchCount >= 3);
      expect(confirmCalls).toBe(1); // sanity: round 1's confirm already resolved, second fetch under way

      // Round 2: user types AGAIN while reevaluateReload's own guarded
      // second fetch (the one issue #209 reports as unguarded) is in
      // flight.
      doc.revision = 7;
      doc.buffer = "typing-2";
      doc.backupName = "bk-2.txt";
      secondFetch.resolve({
        content: "premature-should-not-apply",
        fingerprint: "fp-premature",
        encoding: "UTF-8",
      });

      await reloadPromise;

      expect(fetchCount).toBe(4); // round 2 declined before its own second fetch
      expect(confirmCalls).toBe(2); // re-confirmed once per round — not silently dropped, not silently applied
      expect(doc.buffer).toBe("typing-2");
      expect(doc.dirty).toBe(true);
      expect(doc.backupName).toBe("bk-2.txt");
      expect(doc.fingerprint).toBe("fp-old"); // nothing ever actually applied
    });

    it("closing the tab while reevaluateReload's own second fetch is in flight: discards the result with no mutation to the detached doc and no backup deletion", async () => {
      const doc = makeDocState({
        revision: 5,
        fingerprint: "fp-old",
        buffer: "original",
        dirty: true,
        backupName: "bk-1.txt",
      });
      const harness = createHarness(doc, { confirmDiscard: () => Promise.resolve(true) });

      const firstOuterFetch = deferred<OpenedFixture>();
      const secondFetch = deferred<OpenedFixture>();
      let fetchCount = 0;
      const fetchOpen = () => {
        fetchCount += 1;
        if (fetchCount === 1) return firstOuterFetch.promise;
        if (fetchCount === 2) {
          return Promise.resolve({ content: "external-1", fingerprint: "fp-1", encoding: "UTF-8" });
        }
        if (fetchCount === 3) return secondFetch.promise;
        throw new Error("must not fetch again — the tab is closed, nothing left to re-evaluate for");
      };

      const reloadPromise = harness.issueReload(fetchOpen);
      doc.revision = 6; // same-tab edit routes fetchAndApplyReload into reevaluateReload
      firstOuterFetch.resolve({ content: "stale-outer", fingerprint: "fp-stale", encoding: "UTF-8" });

      await waitUntil(() => fetchCount >= 3);

      harness.tabs.length = 0; // tab closed mid-flight, during reevaluateReload's own second fetch
      secondFetch.resolve({
        content: "premature-should-not-apply",
        fingerprint: "fp-premature",
        encoding: "UTF-8",
      });

      await reloadPromise;

      expect(doc.buffer).toBe("original");
      expect(doc.dirty).toBe(true);
      expect(doc.backupName).toBe("bk-1.txt"); // dropBackup never reached the detached doc
      expect(doc.fingerprint).toBe("fp-old");
    });
  });

  describe("reopen", () => {
    it("typing again after confirming discard, while reevaluateReopen's own second fetch is in flight: the fresh keystrokes are not clobbered, and a stale/premature read is never applied", async () => {
      const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original", dirty: false });
      let confirmCalls = 0;
      const harness = createHarness(doc, {
        confirmDiscard: () => {
          confirmCalls += 1;
          return Promise.resolve(confirmCalls === 1);
        },
      });

      const firstOuterFetch = deferred<OpenedFixture>(); // fetchAndApplyReopen's own await
      const secondFetch = deferred<OpenedFixture>(); // reevaluateReopen's guarded fetch
      let fetchCount = 0;
      const fetchOpen = () => {
        fetchCount += 1;
        if (fetchCount === 1) return firstOuterFetch.promise;
        if (fetchCount === 2) return secondFetch.promise;
        throw new Error("must not fetch a 3rd time — round 2's confirm was declined");
      };

      // doc starts clean, so reopenWithEncoding's own entry dirty-check
      // never fires — the user only types after the IPC is under way,
      // exactly like the existing #159 reopen tests above.
      const reopenPromise = harness.issueReopenWithEncoding(fetchOpen);

      doc.revision = 6;
      doc.dirty = true;
      doc.buffer = "typing-1";
      doc.backupName = "bk-1.txt";
      firstOuterFetch.resolve({ content: "big5-decoded", fingerprint: "fp-new", encoding: "Big5" });

      await waitUntil(() => fetchCount >= 2);
      expect(confirmCalls).toBe(1);

      doc.revision = 7;
      doc.buffer = "typing-2";
      doc.backupName = "bk-2.txt";
      secondFetch.resolve({
        content: "premature-should-not-apply",
        fingerprint: "fp-premature",
        encoding: "Big5",
      });

      await reopenPromise;

      expect(fetchCount).toBe(2);
      expect(confirmCalls).toBe(2);
      expect(doc.buffer).toBe("typing-2");
      expect(doc.dirty).toBe(true);
      expect(doc.backupName).toBe("bk-2.txt");
      expect(doc.encoding).toBe("UTF-8"); // never switched to the requested encoding
    });

    it("closing the tab while reevaluateReopen's own second fetch is in flight: discards the result with no mutation to the detached doc and no backup deletion", async () => {
      const doc = makeDocState({
        revision: 5,
        fingerprint: "fp-old",
        buffer: "original",
        dirty: false,
        backupName: "bk-1.txt",
      });
      const harness = createHarness(doc, { confirmDiscard: () => Promise.resolve(true) });

      const firstOuterFetch = deferred<OpenedFixture>();
      const secondFetch = deferred<OpenedFixture>();
      let fetchCount = 0;
      const fetchOpen = () => {
        fetchCount += 1;
        if (fetchCount === 1) return firstOuterFetch.promise;
        if (fetchCount === 2) return secondFetch.promise;
        throw new Error("must not fetch again — the tab is closed, nothing left to re-evaluate for");
      };

      const reopenPromise = harness.issueReopenWithEncoding(fetchOpen);
      doc.revision = 6;
      doc.dirty = true;
      firstOuterFetch.resolve({ content: "big5-decoded", fingerprint: "fp-new", encoding: "Big5" });

      await waitUntil(() => fetchCount >= 2);

      harness.tabs.length = 0;
      secondFetch.resolve({
        content: "premature-should-not-apply",
        fingerprint: "fp-premature",
        encoding: "Big5",
      });

      await reopenPromise;

      expect(doc.buffer).toBe("original");
      expect(doc.encoding).toBe("UTF-8");
      expect(doc.backupName).toBe("bk-1.txt");
    });
  });

  // No separate control test here for "confirm, then no further interference
  // during the second fetch": issue #159's own "typing during the IPC, then
  // confirming" tests above (reload: "applies a SECOND fresh read, not the
  // pre-await snapshot"; reopen: "applies a SECOND fresh read with the
  // requested encoding") already exercise exactly that window — a same-tab
  // edit routes into reevaluateReload/reevaluateReopen, the user confirms
  // discard, and the resulting post-confirm fetch resolves with zero further
  // interference — so they double as this section's regression control:
  // still green and unchanged post-#209 is the assertion.
});

describe("issue #223 — reevaluateReload's own opening fetch (clean-doc fast path) races a tab close", () => {
  it("closing the tab during reevaluateReload's own opening fetch — reached via a drained pending reload, doc still clean: discards the result with no mutation to the detached doc", async () => {
    // doc.dirty stays false the whole way through: the only reachable gap
    // #223 reports. issueReload can't reach this — its only route into
    // reevaluateReload is via a same-tab edit, which always sets dirty
    // true first (see issueDrainedReload's own doc comment) — so this
    // goes through the drained-pending-reload entry directly, exactly
    // like drainLock would for, say, a watcher-triggered reload that got
    // deferred behind an unrelated save.
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original", dirty: false });
    const harness = createHarness(doc); // no confirmDiscard hook: dirty stays false, never reached

    const openCall = deferred<OpenedFixture>();
    const reloadPromise = harness.issueDrainedReload(() => openCall.promise);

    harness.tabs.length = 0; // tab closed while this opening fetch is in flight
    openCall.resolve({ content: "external-new", fingerprint: "fp-new", encoding: "UTF-8" });

    await reloadPromise;

    expect(doc.buffer).toBe("original");
    expect(doc.dirty).toBe(false);
    expect(doc.fingerprint).toBe("fp-old");
    expect(doc.revision).toBe(5); // applyOpenedForReload never ran — revision unbumped
  });

  it("typing during reevaluateReload's own opening fetch — reached via a drained pending reload: still routes into the dirty-confirm branch normally (control — the already-safe typing path stays safe after the closed-tab guard is added)", async () => {
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original", dirty: false });
    let confirmCalls = 0;
    const harness = createHarness(doc, {
      confirmDiscard: () => {
        confirmCalls += 1;
        return Promise.resolve(true);
      },
    });

    let fetchCount = 0;
    const openCall = deferred<OpenedFixture>();
    const fetchOpen = () => {
      fetchCount += 1;
      if (fetchCount === 1) return openCall.promise;
      // reevaluateReload's own guarded post-confirm second fetch (issue #209).
      return Promise.resolve({ content: "external-v2", fingerprint: "fp-v2", encoding: "UTF-8" });
    };

    const reloadPromise = harness.issueDrainedReload(fetchOpen);

    // A same-tab edit lands while this opening fetch is in flight — must
    // NOT be treated as "closed" by the new guard.
    doc.revision = 6;
    doc.dirty = true;
    doc.buffer = "typing";
    openCall.resolve({ content: "external-new", fingerprint: "fp-new", encoding: "UTF-8" });

    await reloadPromise;

    expect(confirmCalls).toBe(1); // reached the dirty-confirm dialog, not silently dropped as "closed"
    expect(doc.buffer).toBe("external-v2");
    expect(doc.fingerprint).toBe("fp-v2");
    expect(doc.dirty).toBe(false);
  });

  // Test gap named alongside #223 itself: the harness had no reloadPrompts
  // model at all before this file's own createHarness gained one above, so
  // "a recursive 'edited' round's confirm isn't blocked by a leftover
  // reloadPrompts entry from the round that spawned it" previously had only
  // a static argument (the finally's delete runs before the guarded second
  // fetch is even called) and no test pinning it. This drives two full
  // reevaluateReload rounds for the SAME path and asserts round 2 actually
  // reaches its own confirmDiscard call rather than silently returning at
  // `if (reloadPrompts.has(path)) return;` — which is exactly what would
  // happen if a future edit moved the `finally` to wrap the guarded fetch
  // too instead of just the dialog.
  it("a second recursive round's dirty-confirm dialog is not blocked by the first round's already-cleared reloadPrompts entry for the same path", async () => {
    const doc = makeDocState({ revision: 5, fingerprint: "fp-old", buffer: "original", dirty: true });
    let confirmCalls = 0;
    const harness = createHarness(doc, {
      confirmDiscard: () => {
        confirmCalls += 1;
        return Promise.resolve(true); // both rounds confirm
      },
    });

    const firstFetch = deferred<OpenedFixture>(); // round 1's own opening fetch
    const secondFetch = deferred<OpenedFixture>(); // round 1's guarded post-confirm fetch
    let fetchCount = 0;
    const fetchOpen = () => {
      fetchCount += 1;
      if (fetchCount === 1) return firstFetch.promise;
      if (fetchCount === 2) return secondFetch.promise;
      // Round 2's own opening fetch: disk still doesn't match doc's
      // baseline (nothing has ever actually applied), so it re-enters the
      // dirty branch instead of no-oping on a fingerprint match.
      if (fetchCount === 3) {
        return Promise.resolve({ content: "external-3", fingerprint: "fp-3", encoding: "UTF-8" });
      }
      // Round 2's own guarded post-confirm fetch.
      return Promise.resolve({ content: "external-4", fingerprint: "fp-4", encoding: "UTF-8" });
    };

    const reloadPromise = harness.issueDrainedReload(fetchOpen);
    firstFetch.resolve({ content: "external-1", fingerprint: "fp-1", encoding: "UTF-8" });

    await waitUntil(() => fetchCount >= 2 && confirmCalls >= 1);
    // Round 1's dialog has already resolved and reloadPrompts.delete(path)
    // has already run in `finally` — before round 1's own second fetch
    // (fetchCount 2, awaited just above) even settles.

    // A fresh keystroke lands while round 1's guarded second fetch is in
    // flight — routes into round 2 via that fetch's own "edited" verdict.
    doc.revision = 6;
    secondFetch.resolve({ content: "premature", fingerprint: "fp-premature", encoding: "UTF-8" });

    await reloadPromise;

    // If reloadPrompts still held round 1's entry, round 2 would have
    // returned at its own reloadPrompts.has(path) check without ever
    // calling confirmDiscard again or fetching a 4th time.
    expect(confirmCalls).toBe(2);
    expect(fetchCount).toBe(4);
    expect(doc.fingerprint).toBe("fp-4");
    expect(doc.buffer).toBe("external-4");
  });
});

// ---------------------------------------------------------------------------
// main.ts-shaped simulation for runNormalizeFlow's own confirm-dialog and
// representability-IPC awaits (issue #158). Same technique as the
// reload/reopen harness above (main.ts has no *.test.ts of its own — see
// that harness's own header comment): mirrors runNormalizeFlow's control
// flow closely enough to reproduce each race, wired to the real
// captureIdentity/validateIdentity (this module) and the real
// planNormalization (normalize.ts) rather than reimplementing their logic
// independently.
//
// Unlike reload/reopen, the eventual mutation (`editor.replaceContent`)
// writes to a single surface shared by every tab, not a per-doc buffer — so
// the id/revision guard alone isn't sufficient: a doc can be untouched and
// still open (validateIdentity would say "apply") yet no longer be what the
// editor is showing, if the user switched tabs during one of
// runNormalizeFlow's three await gaps (the first confirm, the
// checkRepresentable IPC round trip, the second confirm).
// NormalizeEditorState below models the editor as its own object,
// independent of any NormalizeDocState, precisely so a wrongful cross-tab
// apply is visible as THAT object ending up with tab A's normalized text
// while tab B is active — the bug this section exists to catch.
// normalizeGuardOutcomeSim adds the explicit active-tab check
// showMojibakeRepairWizard already established for this same hazard
// (mojibake.ts's own snapshot-staleness check predates asyncguard.ts, so it
// doesn't reuse captureIdentity/validateIdentity, but the "is this still
// the active tab" half of its reasoning is identical).

interface NormalizeDocState {
  id: number;
  revision: number;
  encoding: string;
}

interface NormalizeTabsState {
  docs: NormalizeDocState[];
  activeId: number | null;
}

/** Stand-in for main.ts's single shared `editor` (editor.ts's
 *  EditorBuffer) — content lives here, not on any particular
 *  NormalizeDocState, so a wrongful cross-tab apply is visible as THIS
 *  object ending up with tab A's normalized text while tab B is active. */
interface NormalizeEditorState {
  content: string;
}

/** Mirrors main.ts's `isUnicodeEncoding`. */
function isUnicodeEncodingSim(encoding: string): boolean {
  return encoding === "UTF-8" || encoding.startsWith("UTF-16");
}

type NormalizeGuardOutcome = "apply" | "silent" | "notify";

/** Mirrors main.ts's `normalizeGuardOutcome` (issue #158): asyncguard.ts's
 *  identity verdict, plus the active-tab check described above. "apply"
 *  only when `doc` is both unchanged since `guard` was captured AND still
 *  the tab the (shared) editor is currently showing. "silent" for a closed
 *  tab or one the user switched away from — nothing useful to tell them
 *  either way, same reasoning as asyncguard.ts's own "closed" verdict and
 *  showMojibakeRepairWizard's activeId check. "notify" only for a
 *  same-tab edit (asyncguard.ts's "edited", while still active): the user
 *  is still looking right at this tab and just confirmed an operation, so
 *  silently discarding it would be confusing. */
function normalizeGuardOutcomeSim(
  tabs: NormalizeTabsState,
  guard: GuardIdentity,
  doc: NormalizeDocState,
): NormalizeGuardOutcome {
  if (tabs.activeId !== guard.id) return "silent";
  const verdict = validateIdentity(guard, doc, tabs.docs.includes(doc));
  if (verdict === "apply") return "apply";
  if (verdict === "closed") return "silent";
  return "notify";
}

interface NormalizeDeps {
  confirmDialog: () => Promise<boolean>;
  checkRepresentable: (text: string, encoding: string) => Promise<{ unmappableCount: number }>;
  /** Fire-and-forget stand-in for main.ts's un-awaited
   *  `void messageDialog(...)` — matches showMojibakeRepairWizard's own
   *  staleContentMessage, a plain acknowledgement nothing needs to wait
   *  on. */
  notifyStale: () => void;
}

/** Mirrors runNormalizeFlow (issue #158): capture identity before the first
 *  await, re-validate (guard + active-tab, via normalizeGuardOutcomeSim)
 *  after every await that precedes the eventual apply — the first confirm,
 *  the representability IPC round trip, and the second
 *  (unrepresentable-chars) confirm — with zero further await between the
 *  last passing check and the apply itself on every path (a "notify" or
 *  "silent" outcome always returns immediately instead of falling through). */
async function runNormalizeFlowSim(
  tabs: NormalizeTabsState,
  editorState: NormalizeEditorState,
  doc: NormalizeDocState,
  form: NormalizeForm,
  deps: NormalizeDeps,
): Promise<void> {
  const guard = captureIdentity(doc);
  const plan = planNormalization(editorState.content, form);
  if (!plan.changed) return;

  const proceed = await deps.confirmDialog();
  if (!proceed) return;
  let outcome = normalizeGuardOutcomeSim(tabs, guard, doc);
  if (outcome === "notify") deps.notifyStale();
  if (outcome !== "apply") return;

  if (!isUnicodeEncodingSim(doc.encoding)) {
    const report = await deps.checkRepresentable(plan.normalized, doc.encoding);
    outcome = normalizeGuardOutcomeSim(tabs, guard, doc);
    if (outcome === "notify") deps.notifyStale();
    if (outcome !== "apply") return;

    if (report.unmappableCount > 0) {
      const proceedAnyway = await deps.confirmDialog();
      if (!proceedAnyway) return;
      outcome = normalizeGuardOutcomeSim(tabs, guard, doc);
      if (outcome === "notify") deps.notifyStale();
      if (outcome !== "apply") return;
    }
  }

  editorState.content = plan.normalized;
}

/** Drains the microtask queue until `predicate` holds (or gives up after 20
 *  ticks) — used to deterministically land a test's own mutation inside a
 *  later await gap (checkRepresentable, the second confirm) that sits
 *  behind one or more earlier awaits a given test resolves immediately
 *  rather than controls directly. Over-waiting is harmless: once the
 *  awaited chain reaches a promise nothing has resolved yet, further ticks
 *  are no-ops, so this always settles as soon as the target call actually
 *  lands. */
async function waitUntil(predicate: () => boolean): Promise<void> {
  for (let i = 0; i < 20 && !predicate(); i++) {
    await Promise.resolve();
  }
}

const NFD_CAFE = "café"; // "café" spelled with a combining acute accent (NFD)
const NFC_CAFE = "café"; // precomposed "café" (NFC)

describe("issue #158 — runNormalizeFlow's own confirm/IPC awaits race a tab switch or same-tab edit", () => {
  describe("first confirm dialog", () => {
    it("switching tabs while the confirm dialog is up: normalized text is not applied to the new active tab's editor, silently", async () => {
      const docA: NormalizeDocState = { id: 1, revision: 0, encoding: "UTF-8" };
      const docB: NormalizeDocState = { id: 2, revision: 0, encoding: "UTF-8" };
      const tabs: NormalizeTabsState = { docs: [docA, docB], activeId: docA.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      const confirmCall = deferred<boolean>();
      let notifyCalls = 0;

      const flowPromise = runNormalizeFlowSim(tabs, editorState, docA, "NFC", {
        confirmDialog: () => confirmCall.promise,
        checkRepresentable: () => {
          throw new Error("UTF-8 doc must never call checkRepresentable");
        },
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      // User switches to tab B while the confirm dialog is still open —
      // mirrors tabs.setActive reassigning activeId; the shared editor now
      // shows B's own content, not A's.
      tabs.activeId = docB.id;
      editorState.content = "tab B's own live content";

      confirmCall.resolve(true);
      await flowPromise;

      expect(editorState.content).toBe("tab B's own live content");
      expect(notifyCalls).toBe(0); // silent — the user isn't looking at A anymore
    });

    it("typing in the same tab while the confirm dialog is up: the fresh edit is not overwritten, and a stale notice fires", async () => {
      const doc: NormalizeDocState = { id: 1, revision: 0, encoding: "UTF-8" };
      const tabs: NormalizeTabsState = { docs: [doc], activeId: doc.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      const confirmCall = deferred<boolean>();
      let notifyCalls = 0;

      const flowPromise = runNormalizeFlowSim(tabs, editorState, doc, "NFC", {
        confirmDialog: () => confirmCall.promise,
        checkRepresentable: () => {
          throw new Error("UTF-8 doc must never call checkRepresentable");
        },
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      // User keeps typing in the same tab while the confirm dialog is open
      // — mirrors the editor's onChange handler bumping doc.revision on
      // every keystroke.
      doc.revision += 1;
      editorState.content = NFD_CAFE + " plus fresh typing";

      confirmCall.resolve(true);
      await flowPromise;

      expect(editorState.content).toBe(NFD_CAFE + " plus fresh typing");
      expect(notifyCalls).toBe(1);
    });
  });

  describe("representability IPC (legacy encoding path)", () => {
    it("switching tabs while checkRepresentable is in flight: not applied, silently", async () => {
      const docA: NormalizeDocState = { id: 1, revision: 0, encoding: "Big5" };
      const docB: NormalizeDocState = { id: 2, revision: 0, encoding: "Big5" };
      const tabs: NormalizeTabsState = { docs: [docA, docB], activeId: docA.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      const repCall = deferred<{ unmappableCount: number }>();
      let checkRepCalls = 0;
      let notifyCalls = 0;

      const flowPromise = runNormalizeFlowSim(tabs, editorState, docA, "NFC", {
        confirmDialog: () => Promise.resolve(true),
        checkRepresentable: () => {
          checkRepCalls += 1;
          return repCall.promise;
        },
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      await waitUntil(() => checkRepCalls > 0);
      expect(checkRepCalls).toBe(1); // sanity: racing the intended await

      tabs.activeId = docB.id;
      editorState.content = "tab B's own live content";

      repCall.resolve({ unmappableCount: 0 });
      await flowPromise;

      expect(editorState.content).toBe("tab B's own live content");
      expect(notifyCalls).toBe(0);
    });

    it("typing in the same tab while checkRepresentable is in flight: the fresh edit is not overwritten, and a stale notice fires", async () => {
      const doc: NormalizeDocState = { id: 1, revision: 0, encoding: "Big5" };
      const tabs: NormalizeTabsState = { docs: [doc], activeId: doc.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      const repCall = deferred<{ unmappableCount: number }>();
      let checkRepCalls = 0;
      let notifyCalls = 0;

      const flowPromise = runNormalizeFlowSim(tabs, editorState, doc, "NFC", {
        confirmDialog: () => Promise.resolve(true),
        checkRepresentable: () => {
          checkRepCalls += 1;
          return repCall.promise;
        },
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      await waitUntil(() => checkRepCalls > 0);
      expect(checkRepCalls).toBe(1);

      doc.revision += 1;
      editorState.content = NFD_CAFE + " plus fresh typing";

      repCall.resolve({ unmappableCount: 0 });
      await flowPromise;

      expect(editorState.content).toBe(NFD_CAFE + " plus fresh typing");
      expect(notifyCalls).toBe(1);
    });
  });

  describe("second (unrepresentable-characters) confirm dialog", () => {
    it("switching tabs while the second confirm dialog is up: not applied, silently", async () => {
      const docA: NormalizeDocState = { id: 1, revision: 0, encoding: "Big5" };
      const docB: NormalizeDocState = { id: 2, revision: 0, encoding: "Big5" };
      const tabs: NormalizeTabsState = { docs: [docA, docB], activeId: docA.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      const secondConfirmCall = deferred<boolean>();
      let confirmCalls = 0;
      let notifyCalls = 0;

      const flowPromise = runNormalizeFlowSim(tabs, editorState, docA, "NFC", {
        confirmDialog: () => {
          confirmCalls += 1;
          return confirmCalls === 1 ? Promise.resolve(true) : secondConfirmCall.promise;
        },
        checkRepresentable: () => Promise.resolve({ unmappableCount: 2 }),
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      await waitUntil(() => confirmCalls > 1);
      expect(confirmCalls).toBe(2); // sanity: racing the second confirm

      tabs.activeId = docB.id;
      editorState.content = "tab B's own live content";

      secondConfirmCall.resolve(true);
      await flowPromise;

      expect(editorState.content).toBe("tab B's own live content");
      expect(notifyCalls).toBe(0);
    });

    it("typing in the same tab while the second confirm dialog is up: the fresh edit is not overwritten, and a stale notice fires", async () => {
      const doc: NormalizeDocState = { id: 1, revision: 0, encoding: "Big5" };
      const tabs: NormalizeTabsState = { docs: [doc], activeId: doc.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      const secondConfirmCall = deferred<boolean>();
      let confirmCalls = 0;
      let notifyCalls = 0;

      const flowPromise = runNormalizeFlowSim(tabs, editorState, doc, "NFC", {
        confirmDialog: () => {
          confirmCalls += 1;
          return confirmCalls === 1 ? Promise.resolve(true) : secondConfirmCall.promise;
        },
        checkRepresentable: () => Promise.resolve({ unmappableCount: 2 }),
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      await waitUntil(() => confirmCalls > 1);
      expect(confirmCalls).toBe(2);

      doc.revision += 1;
      editorState.content = NFD_CAFE + " plus fresh typing";

      secondConfirmCall.resolve(true);
      await flowPromise;

      expect(editorState.content).toBe(NFD_CAFE + " plus fresh typing");
      expect(notifyCalls).toBe(1);
    });
  });

  describe("control — no race", () => {
    it("Unicode-encoding doc: applies normally with a single confirm, no representability check, no dialog regression", async () => {
      const doc: NormalizeDocState = { id: 1, revision: 0, encoding: "UTF-8" };
      const tabs: NormalizeTabsState = { docs: [doc], activeId: doc.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      let notifyCalls = 0;

      await runNormalizeFlowSim(tabs, editorState, doc, "NFC", {
        confirmDialog: () => Promise.resolve(true),
        checkRepresentable: () => {
          throw new Error("UTF-8 doc must never call checkRepresentable");
        },
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      expect(editorState.content).toBe(NFC_CAFE);
      expect(notifyCalls).toBe(0);
    });

    it("legacy-encoding doc with unrepresentable characters: applies normally through all three awaits", async () => {
      const doc: NormalizeDocState = { id: 1, revision: 0, encoding: "Big5" };
      const tabs: NormalizeTabsState = { docs: [doc], activeId: doc.id };
      const editorState: NormalizeEditorState = { content: NFD_CAFE };
      let confirmCalls = 0;
      let checkRepCalls = 0;
      let notifyCalls = 0;

      await runNormalizeFlowSim(tabs, editorState, doc, "NFC", {
        confirmDialog: () => {
          confirmCalls += 1;
          return Promise.resolve(true);
        },
        checkRepresentable: () => {
          checkRepCalls += 1;
          return Promise.resolve({ unmappableCount: 2 });
        },
        notifyStale: () => {
          notifyCalls += 1;
        },
      });

      expect(editorState.content).toBe(NFC_CAFE);
      expect(confirmCalls).toBe(2);
      expect(checkRepCalls).toBe(1);
      expect(notifyCalls).toBe(0);
    });
  });
});

// ---------------------------------------------------------------------------
// main.ts-shaped simulation for the streaming convert/replace completion
// callbacks' own capture-before-IPC / validate-after-IPC guard (issue #163).
// Same technique as the reload/reopen and normalize harnesses above (main.ts
// has no *.test.ts of its own — see the reload/reopen harness's header
// comment): mirrors main.ts's streamCompletionTarget and its two call sites
// (showEncodingMenu's convertFileToEncoding item, the "stream_replace" menu
// case) closely enough to reproduce the race, wired to the real
// captureIdentity/validateIdentity (this module).
//
// Unlike reload/reopen (whose target is always the SAME doc the operation
// captured) and normalize (whose target is the shared editor surface), a
// streaming convert/replace operation's target is a PATH ON DISK: a tab
// closing mid-operation doesn't necessarily mean there's nothing left to
// refresh — a fresh tab may have been reopened onto that same path while the
// (typically long-running) operation ran. StreamTabsState below models
// `tabs.docs`/`tabs.findByPath` as a plain array plus a lookup, precisely so
// a wrongful apply to the original (closed, detached) doc instead of the
// reopened one is visible: it mutates/reloads an object no longer reachable
// from `tabs.docs` at all, while the reopened doc — the one actually still
// on screen — is left showing stale content.

interface StreamDocState {
  id: number;
  path: string;
  revision: number;
  encoding: string;
  withBom: boolean;
}

interface StreamTabsState {
  docs: StreamDocState[];
}

function makeStreamDoc(overrides: Partial<StreamDocState> = {}): StreamDocState {
  return { id: 1, path: "/big.txt", revision: 0, encoding: "UTF-8", withBom: false, ...overrides };
}

/** Mirrors tabs.ts's findByPath. */
function findByPathSim(tabs: StreamTabsState, path: string): StreamDocState | null {
  return tabs.docs.find((d) => d.path === path) ?? null;
}

/** Mirrors main.ts's streamCompletionTarget (issue #163): "apply"/"edited"
 *  return `doc` itself unchanged (both treated the same — see main.ts's own
 *  doc comment for why a streaming op's target can never actually be
 *  edited); "closed" looks up whatever tab is currently showing the same
 *  path, or null if none. */
function streamCompletionTargetSim(
  tabs: StreamTabsState,
  guard: GuardIdentity,
  doc: StreamDocState,
  path: string,
): StreamDocState | null {
  const verdict = validateIdentity(guard, doc, tabs.docs.includes(doc));
  return verdict === "closed" ? findByPathSim(tabs, path) : doc;
}

interface StreamDeps {
  reloadFromDisk: (doc: StreamDocState) => void;
  notifyClosed: () => void;
}

/** Mirrors the streamConvert call site's completion callback (issue #163):
 *  `guard`/`path` captured before runStreamConvert's own internal awaits
 *  (the busy overlay, the streaming IPC call, the blocking result dialog)
 *  start; re-validated once its onConverted fires. */
function streamConvertCompletionSim(
  tabs: StreamTabsState,
  guard: GuardIdentity,
  doc: StreamDocState,
  path: string,
  target: { value: string; withBom: boolean },
  deps: StreamDeps,
): void {
  const resolved = streamCompletionTargetSim(tabs, guard, doc, path);
  if (!resolved) {
    deps.notifyClosed();
    return;
  }
  // Set *before* reloadFromDisk, same ordering main.ts's real call site
  // uses — reloadFromDisk reopens with whatever resolved.encoding already
  // holds.
  resolved.encoding = target.value;
  resolved.withBom = target.withBom;
  deps.reloadFromDisk(resolved);
}

/** Mirrors the "stream_replace" call site's completion callback (issue
 *  #163) — same shape, minus the encoding mutation (a replace never changes
 *  encoding). */
function streamReplaceCompletionSim(
  tabs: StreamTabsState,
  guard: GuardIdentity,
  doc: StreamDocState,
  path: string,
  deps: StreamDeps,
): void {
  const resolved = streamCompletionTargetSim(tabs, guard, doc, path);
  if (!resolved) {
    deps.notifyClosed();
    return;
  }
  deps.reloadFromDisk(resolved);
}

describe("issue #163 — streaming convert/replace completion callbacks race a tab close", () => {
  describe("streamConvert", () => {
    it("tab closed before completion, same path reopened into a fresh tab: the fresh (reopened) tab is reloaded, not the closed doc", () => {
      const closedDoc = makeStreamDoc({ id: 1, encoding: "UTF-8", withBom: false });
      const tabs: StreamTabsState = { docs: [closedDoc] };
      const guard = captureIdentity(closedDoc);

      // Tab closes mid-conversion (tabs.ts close()'s splice, simulated),
      // then the same path is reopened into a DIFFERENT doc object —
      // closedtabs.ts's Reopen Closed Tab, or the user manually reopening
      // it. A fresh id, same path.
      tabs.docs = tabs.docs.filter((d) => d !== closedDoc);
      const reopenedDoc = makeStreamDoc({ id: 2, encoding: "UTF-8", withBom: false });
      tabs.docs.push(reopenedDoc);

      const reloadCalls: StreamDocState[] = [];
      streamConvertCompletionSim(
        tabs,
        guard,
        closedDoc,
        "/big.txt",
        { value: "Big5", withBom: true },
        {
          reloadFromDisk: (d) => reloadCalls.push(d),
          notifyClosed: () => {
            throw new Error("must not notify — a live tab exists for this path");
          },
        },
      );

      expect(reloadCalls).toEqual([reopenedDoc]);
      expect(reopenedDoc.encoding).toBe("Big5");
      expect(reopenedDoc.withBom).toBe(true);
      // The detached doc the callback originally closed over is left
      // completely untouched — proves the mutation landed on the live tab,
      // not a stale reference nothing displays anymore.
      expect(closedDoc.encoding).toBe("UTF-8");
      expect(closedDoc.withBom).toBe(false);
    });

    it("tab closed before completion, no tab reopened for the path: a completion notice fires and zero docs are mutated or reloaded", () => {
      const closedDoc = makeStreamDoc({ id: 1, encoding: "UTF-8", withBom: false });
      const tabs: StreamTabsState = { docs: [] }; // closed, nothing else open anywhere
      const guard = captureIdentity(closedDoc);

      const reloadCalls: StreamDocState[] = [];
      let notifyCalls = 0;
      streamConvertCompletionSim(
        tabs,
        guard,
        closedDoc,
        "/big.txt",
        { value: "Big5", withBom: true },
        {
          reloadFromDisk: (d) => reloadCalls.push(d),
          notifyClosed: () => {
            notifyCalls += 1;
          },
        },
      );

      expect(reloadCalls).toEqual([]);
      expect(notifyCalls).toBe(1);
      expect(closedDoc.encoding).toBe("UTF-8"); // untouched
      expect(closedDoc.withBom).toBe(false);
    });

    it("control — tab never closed: reloads the original doc, unchanged from pre-#163 behavior", () => {
      const doc = makeStreamDoc({ id: 1, encoding: "UTF-8", withBom: false });
      const tabs: StreamTabsState = { docs: [doc] };
      const guard = captureIdentity(doc);

      const reloadCalls: StreamDocState[] = [];
      streamConvertCompletionSim(
        tabs,
        guard,
        doc,
        "/big.txt",
        { value: "Big5", withBom: true },
        {
          reloadFromDisk: (d) => reloadCalls.push(d),
          notifyClosed: () => {
            throw new Error("must not notify — tab is still open");
          },
        },
      );

      expect(reloadCalls).toEqual([doc]);
      expect(doc.encoding).toBe("Big5");
      expect(doc.withBom).toBe(true);
    });

    it("doc still open but its revision moved during the operation (e.g. an unrelated external-change reload landed): still reloads the same doc — 'edited' is treated the same as 'apply'", () => {
      const doc = makeStreamDoc({ id: 1, revision: 0, encoding: "UTF-8", withBom: false });
      const tabs: StreamTabsState = { docs: [doc] };
      const guard = captureIdentity(doc);
      doc.revision = 1; // something else reloaded/reopened this doc while the conversion ran

      const reloadCalls: StreamDocState[] = [];
      streamConvertCompletionSim(
        tabs,
        guard,
        doc,
        "/big.txt",
        { value: "Big5", withBom: false },
        {
          reloadFromDisk: (d) => reloadCalls.push(d),
          notifyClosed: () => {
            throw new Error("must not notify — tab is still open");
          },
        },
      );

      expect(reloadCalls).toEqual([doc]);
      expect(doc.encoding).toBe("Big5");
    });
  });

  describe("streamReplace", () => {
    it("tab closed before completion, same path reopened into a fresh tab: the fresh (reopened) tab is reloaded, not the closed doc", () => {
      const closedDoc = makeStreamDoc({ id: 1 });
      const tabs: StreamTabsState = { docs: [closedDoc] };
      const guard = captureIdentity(closedDoc);

      tabs.docs = tabs.docs.filter((d) => d !== closedDoc);
      const reopenedDoc = makeStreamDoc({ id: 2 });
      tabs.docs.push(reopenedDoc);

      const reloadCalls: StreamDocState[] = [];
      streamReplaceCompletionSim(tabs, guard, closedDoc, "/big.txt", {
        reloadFromDisk: (d) => reloadCalls.push(d),
        notifyClosed: () => {
          throw new Error("must not notify — a live tab exists for this path");
        },
      });

      expect(reloadCalls).toEqual([reopenedDoc]);
    });

    it("tab closed before completion, no tab reopened for the path: a completion notice fires and nothing is reloaded", () => {
      const closedDoc = makeStreamDoc({ id: 1 });
      const tabs: StreamTabsState = { docs: [] };
      const guard = captureIdentity(closedDoc);

      const reloadCalls: StreamDocState[] = [];
      let notifyCalls = 0;
      streamReplaceCompletionSim(tabs, guard, closedDoc, "/big.txt", {
        reloadFromDisk: (d) => reloadCalls.push(d),
        notifyClosed: () => {
          notifyCalls += 1;
        },
      });

      expect(reloadCalls).toEqual([]);
      expect(notifyCalls).toBe(1);
    });

    it("control — tab never closed: reloads the original doc, unchanged from pre-#163 behavior", () => {
      const doc = makeStreamDoc({ id: 1 });
      const tabs: StreamTabsState = { docs: [doc] };
      const guard = captureIdentity(doc);

      const reloadCalls: StreamDocState[] = [];
      streamReplaceCompletionSim(tabs, guard, doc, "/big.txt", {
        reloadFromDisk: (d) => reloadCalls.push(d),
        notifyClosed: () => {
          throw new Error("must not notify — tab is still open");
        },
      });

      expect(reloadCalls).toEqual([doc]);
    });
  });
});

// ---------------------------------------------------------------------------
// main.ts-shaped simulation for saveWithEncoding's own write-failure
// rollback (issue #231, a cosmetic gap #221's own critic review flagged).
// #221 forces a clean doc's dirty=true the instant Save with Encoding
// speculatively applies its target encoding (main.ts:2427-2431 — the
// mutation itself is a save-relevant change with no disk copy yet, exactly
// like a content edit), and #212's own failure-path rollback already
// restores doc.encoding/withBom when the save never actually reaches disk.
// PRE-#231 it never restored the force-dirty transition it caused, though:
// a doc whose buffer still matches disk byte-for-byte (nothing was ever
// written, nothing else changed it) was left showing an unsaved-changes
// marker forever, until the user's next unrelated edit or save happened to
// clear it. Same technique as every other section in this file (main.ts has
// no *.test.ts of its own): mirrors main.ts's saveWithEncoding menu action
// closely enough to reproduce the gap, wired to the real
// captureIdentity/validateIdentity (this module) for the revision+liveness
// guard and the real createBackupPipeline (backuppipeline.ts) for the
// backup-reconciliation half, rather than reimplementing either
// independently.

interface EncRollbackDocState {
  id: number;
  revision: number;
  dirty: boolean;
  encoding: string;
  withBom: boolean;
  speculativeEncoding: { encoding: string; withBom: boolean } | null;
  backupName: string | null;
}

function makeEncRollbackDoc(overrides: Partial<EncRollbackDocState> = {}): EncRollbackDocState {
  return {
    id: 1,
    revision: 0,
    dirty: false,
    encoding: "UTF-8",
    withBom: false,
    speculativeEncoding: null,
    backupName: null,
    ...overrides,
  };
}

/** Mirrors main.ts's module-level `nextRevision` (a single app-wide
 *  monotonic sequence, never reset) — scoped per test via a small counter
 *  closure instead of a shared module-level let, so tests never leak a
 *  sequence position into one another. */
function makeRevisionCounter(start: number): () => number {
  let next = start;
  return () => next++;
}

/** Fake IO for createBackupPipeline: every op resolves on the microtask
 *  queue (no real timers involved), so `waitUntil` below can deterministically
 *  observe a flush landing without needing fake timers. */
function setupBackups(): { backups: BackupPipeline; removedNames: string[] } {
  const removedNames: string[] = [];
  const backups = createBackupPipeline({
    save: () => Promise.resolve(),
    remove: (name) => {
      removedNames.push(name);
      return Promise.resolve();
    },
  });
  return { backups, removedNames };
}

/**
 * Mirrors main.ts's saveWithEncoding menu action
 * (post-#231): applies the target encoding speculatively, force-dirties a
 * clean doc, schedules a backup, runs the save, and on a failed-but-
 * still-current write rolls encoding/withBom back (#212) — plus, since
 * #231, undoes the force-dirty transition and reconciles whatever the
 * scheduled backup flush did, but only when the force actually fired
 * (wasClean — an already-dirty doc's dirty/backup belong to real unsaved
 * edits) AND nothing else touched the doc while the save's own IPC/dialog
 * round trip was in flight: the same capture-before/validate-after shape
 * every other section in this file uses, reusing
 * captureIdentity/validateIdentity directly rather than a bespoke check.
 */
async function saveWithEncodingRollbackSim(
  tabs: { docs: EncRollbackDocState[] },
  doc: EncRollbackDocState,
  target: { encoding: string; withBom: boolean },
  deps: {
    nextRevision: () => number;
    backups: BackupPipeline;
    backupFlush: { schedule: () => void };
    saveFlow: () => Promise<boolean>;
  },
): Promise<void> {
  const original = { encoding: doc.encoding, withBom: doc.withBom };
  doc.encoding = target.encoding;
  doc.withBom = target.withBom;
  doc.speculativeEncoding = original;
  doc.revision = deps.nextRevision();
  // Captured right after the bump above (main.ts:2410) — the rollback below
  // must only undo the force-dirty transition just below when nothing else
  // (a real edit, another save/reload, a tab close) touched the doc in the
  // meantime.
  const forceDirtyGuard = captureIdentity(doc);
  // Whether the force below actually fires: a doc that was already dirty
  // has real unsaved edits (and possibly a backup genuinely covering them)
  // this rollback has no business touching — the {id, revision} guard
  // alone can't tell that case apart, since a non-stale write failure
  // bumps nothing after this action's own bump.
  const wasClean = !doc.dirty;
  if (!doc.dirty) {
    doc.dirty = true;
  }
  deps.backupFlush.schedule();
  const written = await deps.saveFlow();
  if (!written && doc.speculativeEncoding === original) {
    doc.encoding = original.encoding;
    doc.withBom = original.withBom;
    if (
      wasClean &&
      validateIdentity(forceDirtyGuard, doc, tabs.docs.includes(doc)) === "apply"
    ) {
      doc.dirty = false;
      // The backupFlush.schedule() call above may have already landed a
      // hot-exit backup covering the now-reverted dirty transition (its
      // debounce can fire before this failed save's own IPC round trip
      // resolves), or may still be pending. Either way, backups.drop
      // reconciles it: an already-committed backup is queued for deletion
      // and backupName cleared synchronously; a still-pending flush is
      // cancelled via the epoch bump before it ever writes.
      deps.backups.drop(doc);
    }
  }
  if (doc.speculativeEncoding === original) {
    doc.speculativeEncoding = null;
  }
}

describe("issue #231 — saveWithEncoding's own write-failure rollback also undoes the force-dirty transition it caused", () => {
  it("a clean doc, non-stale write failure, no edits during the save: dirty and the already-flushed backup both roll back to clean, not just encoding/withBom", async () => {
    const doc = makeEncRollbackDoc({ dirty: false, revision: 5 });
    const tabs = { docs: [doc] };
    const { backups, removedNames } = setupBackups();
    const saveCall = deferred<boolean>();

    const flowPromise = saveWithEncodingRollbackSim(
      tabs,
      doc,
      { encoding: "Big5", withBom: true },
      {
        nextRevision: makeRevisionCounter(6),
        backups,
        // The debounced flush this action scheduled (main.ts:2435) can land
        // before this failed save's own IPC round trip resolves — modeled
        // here by firing it immediately rather than waiting out a real
        // debounce window (backupflush.test.ts already covers the timer
        // mechanics themselves).
        backupFlush: { schedule: () => void backups.flush(doc, "same content as disk") },
        saveFlow: () => saveCall.promise,
      },
    );

    await waitUntil(() => doc.backupName !== null); // the scheduled flush has landed
    const flushedName = doc.backupName;
    saveCall.resolve(false); // non-stale write failure: permission denied, disk full, ...
    await flowPromise;

    expect(doc.encoding).toBe("UTF-8"); // #212's own rollback, unaffected
    expect(doc.dirty).toBe(false);
    expect(doc.backupName).toBeNull();
    expect(removedNames).toEqual([flushedName]);
  });

  it("no backup was ever flushed before the failure resolves (still within the debounce window): the reconciling drop is a harmless no-op — no delete IPC fires", async () => {
    const doc = makeEncRollbackDoc({ dirty: false, revision: 5 });
    const tabs = { docs: [doc] };
    const { backups, removedNames } = setupBackups();
    const saveCall = deferred<boolean>();

    const flowPromise = saveWithEncodingRollbackSim(
      tabs,
      doc,
      { encoding: "Big5", withBom: true },
      {
        nextRevision: makeRevisionCounter(6),
        backups,
        backupFlush: { schedule: () => {} }, // debounce never fires before the save settles
        saveFlow: () => saveCall.promise,
      },
    );

    saveCall.resolve(false);
    await flowPromise;

    expect(doc.dirty).toBe(false);
    expect(doc.backupName).toBeNull();
    expect(removedNames).toEqual([]); // nothing was ever written, so nothing needed deleting
  });

  it("a doc that was ALREADY dirty before Save with Encoding (real unsaved edits, backup cover in place): a non-stale write failure leaves dirty, backupName, and the backup file all untouched — the force never happened, so there is nothing to roll back", async () => {
    const doc = makeEncRollbackDoc({ dirty: true, revision: 5, backupName: "bk-real-edits.txt" });
    const tabs = { docs: [doc] };
    const { backups, removedNames } = setupBackups();
    const saveCall = deferred<boolean>();

    const flowPromise = saveWithEncodingRollbackSim(
      tabs,
      doc,
      { encoding: "Big5", withBom: true },
      {
        nextRevision: makeRevisionCounter(6),
        backups,
        backupFlush: { schedule: () => {} },
        saveFlow: () => saveCall.promise,
      },
    );

    // Non-stale write failure with zero interference: revision never moves
    // after this action's own bump, so the {id, revision} guard alone still
    // says "apply" — only the wasClean gate stands between this doc's real
    // unsaved edits and a spurious-clean wipe (dirty=false + backup
    // deleted, i.e. silent data loss on the next close sweep — an order of
    // magnitude worse than the spurious-dirty cosmetic bug #231 itself).
    saveCall.resolve(false);
    await flowPromise;

    expect(doc.encoding).toBe("UTF-8"); // #212's own rollback still applies
    expect(doc.dirty).toBe(true); // real unsaved edits — must survive
    expect(doc.backupName).toBe("bk-real-edits.txt"); // still the only cover for those edits
    expect(removedNames).toEqual([]); // the backup file itself was never deleted
  });

  it("a same-tab edit lands while the save's own IPC is in flight: encoding/withBom still roll back (#212, unaffected), but dirty and the backup — now genuinely covering that edit — are left untouched", async () => {
    const doc = makeEncRollbackDoc({ dirty: false, revision: 5 });
    const tabs = { docs: [doc] };
    const { backups, removedNames } = setupBackups();
    const revision = makeRevisionCounter(6);
    const saveCall = deferred<boolean>();

    const flowPromise = saveWithEncodingRollbackSim(
      tabs,
      doc,
      { encoding: "Big5", withBom: true },
      {
        nextRevision: revision,
        backups,
        backupFlush: { schedule: () => {} },
        saveFlow: () => saveCall.promise,
      },
    );

    // A real keystroke lands while the save's IPC round trip is still in
    // flight — mirrors the editor's onChange handler bumping doc.revision
    // unconditionally (main.ts:384) and its own backup cover landing.
    doc.revision = revision();
    doc.backupName = "bk-edited.txt";

    saveCall.resolve(false);
    await flowPromise;

    expect(doc.encoding).toBe("UTF-8");
    expect(doc.dirty).toBe(true); // real unsaved content — must survive
    expect(doc.backupName).toBe("bk-edited.txt"); // must survive — still the only cover for the edit
    expect(removedNames).toEqual([]);
  });

  it("the tab closes while the save's own IPC is in flight: encoding still rolls back (#212, unguarded), but dirty and the backup are left untouched on the now-detached doc", async () => {
    const doc = makeEncRollbackDoc({ dirty: false, revision: 5, backupName: "bk-1.txt" });
    const tabs = { docs: [doc] };
    const { backups, removedNames } = setupBackups();
    const saveCall = deferred<boolean>();

    const flowPromise = saveWithEncodingRollbackSim(
      tabs,
      doc,
      { encoding: "Big5", withBom: true },
      {
        nextRevision: makeRevisionCounter(6),
        backups,
        backupFlush: { schedule: () => {} },
        saveFlow: () => saveCall.promise,
      },
    );

    tabs.docs.length = 0; // tab closed mid-flight — tabs.ts close()'s splice, simulated

    saveCall.resolve(false);
    await flowPromise;

    expect(doc.encoding).toBe("UTF-8"); // #212's own rollback isn't liveness-gated — pre-existing, unchanged
    expect(doc.dirty).toBe(true); // left exactly as the force-dirty transition set it
    expect(doc.backupName).toBe("bk-1.txt"); // backups.drop never reached the detached doc
    expect(removedNames).toEqual([]);
  });

  it("stays dormant for a stale failure resolved via reload: reload's own applyOpenedForReload already cleared speculativeEncoding and set its own dirty/backup state before saveFlow even resolves", async () => {
    const doc = makeEncRollbackDoc({ dirty: false, revision: 5 });
    const tabs = { docs: [doc] };
    const { backups, removedNames } = setupBackups();
    let dropCalls = 0;
    const trackedBackups: BackupPipeline = {
      ...backups,
      drop: (d) => {
        dropCalls += 1;
        backups.drop(d);
      },
    };

    const flowPromise = saveWithEncodingRollbackSim(
      tabs,
      doc,
      { encoding: "Big5", withBom: true },
      {
        nextRevision: makeRevisionCounter(6),
        backups: trackedBackups,
        backupFlush: { schedule: () => {} },
        // Mirrors the stale-confirm dialog's own "reload" choice: saveFlow's
        // internal reloadFromDisk call applies before saveFlow itself
        // resolves, exactly like applyOpenedForReload (dirty=false, backup
        // dropped, a fresh revision, speculativeEncoding cleared) — see this
        // file's own applyOpened helper above for the same shape.
        saveFlow: async () => {
          doc.encoding = "Shift_JIS"; // whatever encoding the reload actually decoded with
          doc.dirty = false;
          doc.revision = 999; // a fresh baseline, unrelated to this call's own guard
          trackedBackups.drop(doc);
          doc.speculativeEncoding = null;
          return false;
        },
      },
    );

    await flowPromise;

    // The outer `doc.speculativeEncoding === original` gate (#212, already
    // shipped) — not anything issue #231 added — is what keeps this
    // dormant: reload already replaced the marker, so neither the
    // encoding/withBom restore NOR this fix's own dirty/backup logic ever
    // runs.
    expect(doc.encoding).toBe("Shift_JIS"); // NOT reverted to the pre-speculative "UTF-8"
    expect(doc.dirty).toBe(false); // reload's own value, not this fix's
    expect(dropCalls).toBe(1); // only reload's own call — no redundant second drop
    expect(removedNames).toEqual([]);
  });
});
