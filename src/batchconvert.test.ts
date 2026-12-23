import { afterEach, describe, expect, it, vi } from "vitest";

const scanBatchConversion = vi.fn();
const executeBatchConversion = vi.fn();
vi.mock("./ipc", () => ({
  scanBatchConversion: (...args: unknown[]) =>
    (scanBatchConversion as (...a: unknown[]) => unknown)(...args),
  executeBatchConversion: (...args: unknown[]) =>
    (executeBatchConversion as (...a: unknown[]) => unknown)(...args),
}));

const openDialog = vi.fn();
const confirmDialog = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (...args: unknown[]) => (openDialog as (...a: unknown[]) => unknown)(...args),
  confirm: (...args: unknown[]) => (confirmDialog as (...a: unknown[]) => unknown)(...args),
}));

// vi.mock calls above are hoisted above this static import by vitest, so
// ./ipc and @tauri-apps/plugin-dialog are already mocked by the time
// ./batchconvert is evaluated — same pattern as theme.test.ts.
import {
  batchEncodingChoices,
  batchLineEndingChoices,
  countByStatus,
  lineEndingDisplay,
  parseExtensions,
  selectedConvertTargets,
  showBatchConvert,
} from "./batchconvert";
import { encodingChoices } from "./encodings";
import { t } from "./i18n";
import type {
  BatchConvertResult,
  BatchConvertTarget,
  BatchEntry,
  BatchScanError,
  BatchScanReport,
} from "./ipc";

describe("parseExtensions", () => {
  it("splits on commas and trims whitespace", () => {
    expect(parseExtensions(" txt, md ,csv")).toEqual(["txt", "md", "csv"]);
  });

  it("lowercases and strips a leading dot", () => {
    expect(parseExtensions(".TXT, .Md")).toEqual(["txt", "md"]);
  });

  it("strips multiple leading dots", () => {
    expect(parseExtensions("..txt")).toEqual(["txt"]);
  });

  it("drops empty segments from stray commas", () => {
    expect(parseExtensions("txt,,md,")).toEqual(["txt", "md"]);
  });

  it("de-duplicates case-insensitively", () => {
    expect(parseExtensions("txt,TXT,txt")).toEqual(["txt"]);
  });

  it("returns an empty array for blank input (matches every file)", () => {
    expect(parseExtensions("")).toEqual([]);
    expect(parseExtensions("   ")).toEqual([]);
    expect(parseExtensions(",,,")).toEqual([]);
  });
});

function entry(
  status: string,
  path = `/f-${status}.txt`,
  detected = "Big5",
  byteDrift = false,
): BatchEntry {
  return { path, detected, status, lineEnding: "LF", byteDrift, fingerprint: { of: path } };
}

/** What Convert sends for a file that `entry` reported. */
function target(path: string): BatchConvertTarget {
  return { path, expectedFingerprint: { of: path } };
}

function scanError(path: string, message = "Permission denied (os error 13)"): BatchScanError {
  return { path, message };
}

/** Builds a full `BatchScanReport` mock, defaulting to an exhaustive scan
 *  (no `scanErrors`) — matches every pre-issue-#116 test fixture in this
 *  file exactly, with issue #116 tests passing a non-empty second arg. */
function report(entries: BatchEntry[], scanErrors: BatchScanError[] = []): BatchScanReport {
  return { entries, scanErrors };
}

describe("countByStatus", () => {
  it("tallies every known status independently", () => {
    const entries = [
      entry("convertible"),
      entry("convertible"),
      entry("alreadyTarget"),
      entry("lossy"),
      entry("undecodable"),
      entry("tooLarge"),
    ];
    expect(countByStatus(entries)).toEqual({
      convertible: 2,
      alreadyTarget: 1,
      lossy: 1,
      undecodable: 1,
      tooLarge: 1,
      byteDrift: 0,
    });
  });

  it("returns all zeros for an empty report", () => {
    expect(countByStatus([])).toEqual({
      convertible: 0,
      alreadyTarget: 0,
      lossy: 0,
      undecodable: 0,
      tooLarge: 0,
      byteDrift: 0,
    });
  });

  it("ignores an unrecognized status rather than throwing", () => {
    expect(countByStatus([entry("somethingNew")])).toEqual({
      convertible: 0,
      alreadyTarget: 0,
      lossy: 0,
      undecodable: 0,
      tooLarge: 0,
      byteDrift: 0,
    });
  });

  // Issue #96 (3/3): byteDrift is orthogonal to status — tallied
  // independently, not as one of the mutually-exclusive status buckets.
  it("tallies byteDrift independently of status, counting only flagged entries", () => {
    const entries = [
      entry("alreadyTarget", "/a.txt", "Big5", true),
      entry("alreadyTarget", "/b.txt", "Big5", false),
      entry("convertible", "/c.txt", "UTF-8", false),
    ];
    expect(countByStatus(entries)).toEqual({
      convertible: 1,
      alreadyTarget: 2,
      lossy: 0,
      undecodable: 0,
      tooLarge: 0,
      byteDrift: 1,
    });
  });
});

describe("selectedConvertTargets", () => {
  function selectedPaths(entries: BatchEntry[], unchecked: ReadonlySet<string>): string[] {
    return selectedConvertTargets(entries, unchecked).map((target) => target.path);
  }

  it("sends each file's scanned fingerprint back untouched", () => {
    const fingerprint = { len: 4, modified: { secs: 1, nanos: 2 } };
    const scanned = { ...entry("convertible", "/a.txt"), fingerprint };
    expect(selectedConvertTargets([scanned], new Set())).toEqual([
      { path: "/a.txt", expectedFingerprint: fingerprint },
    ]);
  });

  it("returns every convertible path when nothing is unchecked (all-checked, matches pre-checkbox behavior)", () => {
    const entries = [
      entry("convertible", "/a.txt"),
      entry("alreadyTarget", "/b.txt"),
      entry("convertible", "/c.txt"),
    ];
    expect(selectedPaths(entries, new Set())).toEqual(["/a.txt", "/c.txt"]);
  });

  it("excludes only the unchecked convertible paths, preserving report order (partially checked)", () => {
    const entries = [
      entry("convertible", "/a.txt"),
      entry("convertible", "/b.txt"),
      entry("convertible", "/c.txt"),
    ];
    expect(selectedPaths(entries, new Set(["/b.txt"]))).toEqual(["/a.txt", "/c.txt"]);
  });

  it("returns an empty array when every convertible path is unchecked (all-unchecked)", () => {
    const entries = [entry("convertible", "/a.txt"), entry("convertible", "/b.txt")];
    expect(selectedPaths(entries, new Set(["/a.txt", "/b.txt"]))).toEqual([]);
  });

  it("never lets a non-convertible row's path affect the result, even if it appears in unchecked", () => {
    const entries = [
      entry("convertible", "/a.txt"),
      entry("alreadyTarget", "/b.txt"),
      entry("lossy", "/c.txt"),
    ];
    // /b.txt and /c.txt were never eligible in the first place — marking
    // them "unchecked" is a no-op since only convertible rows are kept
    // them; only a convertible row's checkbox can change the outcome.
    expect(selectedPaths(entries, new Set(["/b.txt", "/c.txt"]))).toEqual(["/a.txt"]);
  });

  it("ignores stale paths in unchecked that don't appear in entries at all", () => {
    const entries = [entry("convertible", "/a.txt")];
    expect(selectedPaths(entries, new Set(["/nonexistent.txt"]))).toEqual(["/a.txt"]);
  });

  it("returns an empty array for an empty report regardless of unchecked contents", () => {
    expect(selectedPaths([], new Set(["/a.txt"]))).toEqual([]);
  });

  it("treats a fresh empty Set (the post-reset state after invalidateScan/renderReport) as fully selected again", () => {
    const entries = [entry("convertible", "/a.txt"), entry("convertible", "/b.txt")];
    const staleUnchecked = new Set(["/a.txt"]);
    expect(selectedPaths(entries, staleUnchecked)).toEqual(["/b.txt"]);
    // A rescan replaces the closure's uncheckedPaths with `new Set()`
    // (see invalidateScan/renderReport in batchconvert.ts) rather than
    // carrying the old exclusion forward — simulate that reset here.
    expect(selectedPaths(entries, new Set())).toEqual(["/a.txt", "/b.txt"]);
  });
});

describe("batchEncodingChoices", () => {
  it("prepends a keep-current-encoding pseudo-choice as the first option", () => {
    const choices = batchEncodingChoices();
    expect(choices[0].value).toBe("keep");
  });

  it("otherwise matches the shared encodingChoices list exactly", () => {
    expect(batchEncodingChoices().slice(1)).toEqual(encodingChoices());
  });
});

describe("batchLineEndingChoices", () => {
  it("defaults to keep, followed by LF and CRLF", () => {
    const choices = batchLineEndingChoices();
    expect(choices.map((c) => c.value)).toEqual(["keep", "LF", "CRLF"]);
  });

  it("gives every choice a non-empty label", () => {
    for (const choice of batchLineEndingChoices()) {
      expect(choice.label.length).toBeGreaterThan(0);
    }
  });
});

describe("lineEndingDisplay", () => {
  it("passes LF, CRLF, and CR through unchanged", () => {
    expect(lineEndingDisplay("LF")).toBe("LF");
    expect(lineEndingDisplay("CRLF")).toBe("CRLF");
    // "CR" (lone \r, Classic Mac line endings — issue #82): batch
    // conversion never targets CR, but a source file's *detected* line
    // ending can be CR and must still render in the scan report.
    expect(lineEndingDisplay("CR")).toBe("CR");
  });

  it("looks up Mixed through the i18n dictionary rather than passing it through raw", () => {
    expect(lineEndingDisplay("Mixed")).toBe(t("batchConvert.lineEndingMixed"));
  });

  it("passes an empty (unknown) value through unchanged", () => {
    expect(lineEndingDisplay("")).toBe("");
  });
});

// showBatchConvert builds its own DOM (no framework), and batchconvert.ts
// never touches the WebView directly, so this is driveable in jsdom same
// as theme.test.ts drives preferences.ts — see the vi.mock block up top.
function flush(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

/** A promise plus its resolve/reject, exposed for manual settlement —
 *  lets a test hold an IPC mock's response open across other synchronous
 *  actions (e.g. an input change) before deciding when it "arrives". */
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

function checkboxes(panel: HTMLElement): HTMLInputElement[] {
  return Array.from(
    panel.querySelectorAll<HTMLInputElement>(".batchconvert-row-checkbox input[type=checkbox]"),
  );
}

async function openAndScan(
  entries: BatchEntry[],
  scanErrors: BatchScanError[] = [],
): Promise<HTMLElement> {
  openDialog.mockResolvedValue("/some/folder");
  scanBatchConversion.mockResolvedValue(report(entries, scanErrors));
  showBatchConvert();
  const panel = document.querySelector(".batchconvert-panel") as HTMLElement;
  (panel.querySelector(".batchconvert-folder") as HTMLButtonElement).click();
  await flush();
  (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
  await flush();
  return panel;
}

describe("showBatchConvert — per-row checkbox (DOM)", () => {
  afterEach(() => {
    // Let the currently-open dialog's own Escape handler clean up its
    // document-level listeners (mirrors a real dismiss); the overlay
    // removal is a fallback in case nothing was open.
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    document.querySelector(".batchconvert-overlay")?.remove();
    scanBatchConversion.mockReset();
    executeBatchConversion.mockReset();
    openDialog.mockReset();
    confirmDialog.mockReset();
  });

  it("gives every convertible row a checked checkbox, and non-convertible rows none", async () => {
    const panel = await openAndScan([
      entry("convertible", "/a.txt"),
      entry("alreadyTarget", "/b.txt"),
      entry("lossy", "/c.txt"),
    ]);
    expect(panel.querySelectorAll(".batchconvert-row")).toHaveLength(3);
    const boxes = checkboxes(panel);
    expect(boxes).toHaveLength(1);
    expect(boxes[0].checked).toBe(true);
  });

  it("unchecking a row lowers the Convert button's count; re-checking restores it", async () => {
    const panel = await openAndScan([
      entry("convertible", "/a.txt"),
      entry("convertible", "/b.txt"),
    ]);
    const convertButton = panel.querySelector(".batchconvert-convert") as HTMLButtonElement;
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 2));
    expect(convertButton.disabled).toBe(false);

    const boxes = checkboxes(panel);
    boxes[0].checked = false;
    boxes[0].dispatchEvent(new Event("change"));
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 1));
    expect(convertButton.disabled).toBe(false);

    boxes[0].checked = true;
    boxes[0].dispatchEvent(new Event("change"));
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 2));
  });

  it("disables Convert once every row is unchecked", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt")]);
    const convertButton = panel.querySelector(".batchconvert-convert") as HTMLButtonElement;
    const box = checkboxes(panel)[0];
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    expect(convertButton.disabled).toBe(true);
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 0));
  });

  it("Convert sends only the checked subset, and the confirm prompt counts only those", async () => {
    const panel = await openAndScan([
      entry("convertible", "/a.txt"),
      entry("convertible", "/b.txt"),
      entry("convertible", "/c.txt"),
    ]);
    const boxes = checkboxes(panel);
    boxes[1].checked = false; // exclude /b.txt
    boxes[1].dispatchEvent(new Event("change"));

    confirmDialog.mockResolvedValue(true);
    executeBatchConversion.mockResolvedValue([
      { path: "/a.txt", ok: true, message: "", changedSinceScan: false },
      { path: "/c.txt", ok: true, message: "", changedSinceScan: false },
    ]);
    (panel.querySelector(".batchconvert-convert") as HTMLButtonElement).click();
    await flush();

    expect(confirmDialog).toHaveBeenCalledWith(
      t("batchConvert.confirmMessage", 2),
      expect.objectContaining({ title: t("batchConvert.title") }),
    );
    expect(executeBatchConversion).toHaveBeenCalledWith(
      [target("/a.txt"), target("/c.txt")],
      expect.anything(),
      expect.anything(),
      expect.anything(),
    );
  });

  it("lists a file that changed after the scan, in the user's language", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt")]);
    confirmDialog.mockResolvedValue(true);
    executeBatchConversion.mockResolvedValue([
      { path: "/a.txt", ok: false, message: "core text", changedSinceScan: true },
    ]);
    (panel.querySelector(".batchconvert-convert") as HTMLButtonElement).click();
    await flush();
    const row = panel.querySelector(".batchconvert-row-failed") as HTMLElement;
    expect(row.textContent).toContain(t("batchConvert.changedSinceScan"));
    expect(row.textContent).not.toContain("core text");
  });

  it("invalidating the scan after an exclusion clears checkbox state — the next report starts fully selected", async () => {
    const panel = await openAndScan([
      entry("convertible", "/a.txt"),
      entry("convertible", "/b.txt"),
    ]);
    const convertButton = panel.querySelector(".batchconvert-convert") as HTMLButtonElement;
    checkboxes(panel)[0].checked = false;
    checkboxes(panel)[0].dispatchEvent(new Event("change"));
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 1));

    // Changing the extension filter voids the report (existing
    // invalidateScan behavior, unrelated to this feature) — Convert must
    // go back to disabled/0 and every row must disappear.
    const extInput = panel.querySelector(".batchconvert-ext") as HTMLInputElement;
    extInput.value = "md";
    extInput.dispatchEvent(new Event("input"));
    expect(convertButton.disabled).toBe(true);
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 0));
    expect(panel.querySelectorAll(".batchconvert-row")).toHaveLength(0);

    // Rescanning must start fully selected again: /a.txt's earlier
    // exclusion must not survive invalidateScan into the new report.
    scanBatchConversion.mockResolvedValueOnce(
      report([entry("convertible", "/a.txt"), entry("convertible", "/b.txt")]),
    );
    (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
    await flush();
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 2));
    const boxes = checkboxes(panel);
    expect(boxes[0].checked).toBe(true);
    expect(boxes[1].checked).toBe(true);
  });
});

// Issue #95 (P1): a scan's dry-run report and Convert's actual execution
// parameters could decouple. Two independent failure modes, covered
// separately below: (1) a scan response that arrives after the inputs
// changed could still render, because invalidateScan did nothing while
// lastEntries was still empty (e.g. a first scan still in flight); (2)
// even a legitimately-rendered report's Convert re-read the *current*
// encoding/line-ending controls instead of the ones the report was
// scanned with.
describe("showBatchConvert — stale scan response discarded (issue #95)", () => {
  afterEach(() => {
    // Mirrors the per-row checkbox describe block above: let the open
    // dialog's own Escape handler clean up its document-level listeners.
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    document.querySelector(".batchconvert-overlay")?.remove();
    scanBatchConversion.mockReset();
    executeBatchConversion.mockReset();
    openDialog.mockReset();
    confirmDialog.mockReset();
  });

  it("a scan superseded by an input change before it resolves is discarded unrendered, and does not enable Convert", async () => {
    openDialog.mockResolvedValue("/some/folder");
    const scanA = deferred<BatchScanReport>();
    scanBatchConversion.mockReturnValueOnce(scanA.promise);

    showBatchConvert();
    const panel = document.querySelector(".batchconvert-panel") as HTMLElement;
    (panel.querySelector(".batchconvert-folder") as HTMLButtonElement).click();
    await flush();

    const convertButton = panel.querySelector(".batchconvert-convert") as HTMLButtonElement;
    const encodingSelect = panel.querySelector(".batchconvert-encoding") as HTMLSelectElement;

    // Start scan A; its IPC promise is left unresolved (still in flight).
    (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
    await flush();
    expect(scanBatchConversion).toHaveBeenCalledTimes(1);

    // Switch the target to B before A resolves. lastEntries is still []
    // here — no report has ever rendered — which is exactly the state the
    // old invalidateScan's `lastEntries.length === 0` early return did
    // nothing for; it must still invalidate A's in-flight request.
    encodingSelect.value = "1";
    encodingSelect.dispatchEvent(new Event("change"));

    // A's stale response now arrives.
    scanA.resolve(report([entry("convertible", "/a.txt")]));
    await flush();

    // Discarded outright: no rows rendered, Convert not enabled by a
    // report scanned for A that nobody reviewed against B.
    expect(panel.querySelectorAll(".batchconvert-row")).toHaveLength(0);
    expect(convertButton.disabled).toBe(true);

    // A real scan under B completes next and must render/enable
    // normally — proving the discard above isn't a permanently stuck
    // state.
    const scanB = deferred<BatchScanReport>();
    scanBatchConversion.mockReturnValueOnce(scanB.promise);
    (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
    await flush();
    scanB.resolve(report([entry("convertible", "/b.txt")]));
    await flush();

    expect(panel.querySelectorAll(".batchconvert-row")).toHaveLength(1);
    expect(convertButton.disabled).toBe(false);
    expect(convertButton.textContent).toBe(t("batchConvert.convertButton", 1));
  });

  it("a superseded scan that rejects is discarded without disturbing the current state", async () => {
    openDialog.mockResolvedValue("/some/folder");
    const scanA = deferred<BatchScanReport>();
    scanBatchConversion.mockReturnValueOnce(scanA.promise);

    showBatchConvert();
    const panel = document.querySelector(".batchconvert-panel") as HTMLElement;
    (panel.querySelector(".batchconvert-folder") as HTMLButtonElement).click();
    await flush();

    const convertButton = panel.querySelector(".batchconvert-convert") as HTMLButtonElement;
    const encodingSelect = panel.querySelector(".batchconvert-encoding") as HTMLSelectElement;

    (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
    await flush();

    // Supersede A, then let A's IPC reject: the stale error must not clobber
    // the (now B-oriented) state — same generation guard as the success path.
    encodingSelect.value = "1";
    encodingSelect.dispatchEvent(new Event("change"));
    scanA.reject(new Error("stale scan failed"));
    await flush();

    expect(panel.querySelectorAll(".batchconvert-row")).toHaveLength(0);
    expect(convertButton.disabled).toBe(true);

    // A fresh scan under B still works — the discard didn't wedge anything.
    const scanB = deferred<BatchScanReport>();
    scanBatchConversion.mockReturnValueOnce(scanB.promise);
    (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
    await flush();
    scanB.resolve(report([entry("convertible", "/b.txt")]));
    await flush();

    expect(panel.querySelectorAll(".batchconvert-row")).toHaveLength(1);
    expect(convertButton.disabled).toBe(false);
  });

  it("Convert executes with the scan's bound parameter snapshot, not the controls' current values", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt")]);
    // openAndScan scans with both selects at their default (index 0 —
    // KEEP_ENCODING — and "keep" line ending).
    const convertButton = panel.querySelector(".batchconvert-convert") as HTMLButtonElement;
    const encodingSelect = panel.querySelector(".batchconvert-encoding") as HTMLSelectElement;
    const lineEndingSelect = panel.querySelector(
      ".batchconvert-lineending-select",
    ) as HTMLSelectElement;

    // Move the controls to a different target directly, without the
    // change event that would otherwise invalidate the report — isolating
    // what runConvert itself reads from. It must be the bound snapshot,
    // never these elements, regardless of how their values came to
    // differ from what was scanned.
    encodingSelect.value = "1";
    lineEndingSelect.value = "CRLF";

    confirmDialog.mockResolvedValue(true);
    executeBatchConversion.mockResolvedValue([{ path: "/a.txt", ok: true, message: "", changedSinceScan: false }]);
    convertButton.click();
    await flush();

    const scannedChoice = batchEncodingChoices()[0];
    expect(executeBatchConversion).toHaveBeenCalledWith(
      [target("/a.txt")],
      scannedChoice.value,
      scannedChoice.withBom,
      "keep",
    );
  });
});

// Issue #97 (P2): closing the overlay (outside click or Escape) while a
// scan or convert IPC call is in flight looked like a cancel but wasn't —
// the Rust side has no cancellation token, so the batch write kept running
// unobserved after the panel vanished. `close` now mirrors streamreplace.ts's
// busy guard: a no-op while `busy` is true.
//
// Also covers the P3 finding from #95's adversarial review: `runConvert`
// used to only set `busy = true` *after* the confirm dialog resolved, so
// the confirm await was a window where Scan/Convert stayed enabled and the
// overlay stayed closable — a second action could interleave before the
// user even answered the prompt. `busy` now starts before the confirm
// dialog opens; cancelling it must restore the pre-confirm state rather
// than leaving the panel stuck disabled.
describe("showBatchConvert — busy guard blocks close (issue #97)", () => {
  afterEach(() => {
    // Mirrors the other DOM describe blocks: let the open dialog's own
    // Escape handler clean up its document-level listeners when busy is
    // already false; the overlay removal is a fallback otherwise.
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    document.querySelector(".batchconvert-overlay")?.remove();
    scanBatchConversion.mockReset();
    executeBatchConversion.mockReset();
    openDialog.mockReset();
    confirmDialog.mockReset();
  });

  function overlayEl(): HTMLElement | null {
    return document.querySelector(".batchconvert-overlay");
  }

  function dispatchOutsideClick(): void {
    // The listener is registered on `document`; dispatching directly on
    // the overlay backdrop (a mousedown target outside `.batchconvert-panel`)
    // and letting it bubble reproduces a real click-away.
    overlayEl()?.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  }

  function dispatchEscape(): void {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  }

  it("overlay_cannot_be_closed_during_conversion", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt")]);
    confirmDialog.mockResolvedValue(true);
    const exec = deferred<BatchConvertResult[]>();
    executeBatchConversion.mockReturnValueOnce(exec.promise);

    (panel.querySelector(".batchconvert-convert") as HTMLButtonElement).click();
    await flush();

    // executeBatchConversion is in flight (the deferred promise hasn't
    // settled) — neither close path may remove the overlay.
    expect(overlayEl()).not.toBeNull();
    dispatchOutsideClick();
    expect(overlayEl()).not.toBeNull();
    dispatchEscape();
    expect(overlayEl()).not.toBeNull();

    exec.resolve([{ path: "/a.txt", ok: true, message: "", changedSinceScan: false }]);
    await flush();

    // The write finished (renderResults ran, busy cleared) — closing
    // works normally again.
    dispatchEscape();
    expect(overlayEl()).toBeNull();
  });

  it("overlay_cannot_be_closed_during_scan", async () => {
    openDialog.mockResolvedValue("/some/folder");
    const scan = deferred<BatchScanReport>();
    scanBatchConversion.mockReturnValueOnce(scan.promise);

    showBatchConvert();
    const panel = document.querySelector(".batchconvert-panel") as HTMLElement;
    (panel.querySelector(".batchconvert-folder") as HTMLButtonElement).click();
    await flush();
    (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
    await flush();

    // scanBatchConversion is in flight — same guard applies to a scan as
    // to a convert (the issue report calls out both).
    expect(overlayEl()).not.toBeNull();
    dispatchOutsideClick();
    expect(overlayEl()).not.toBeNull();
    dispatchEscape();
    expect(overlayEl()).not.toBeNull();

    scan.resolve(report([entry("convertible", "/a.txt")]));
    await flush();

    dispatchEscape();
    expect(overlayEl()).toBeNull();
  });

  it("convert_cancelled_at_confirm_restores_closable_state", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt")]);
    const scanButton = panel.querySelector(".batchconvert-scan") as HTMLButtonElement;
    const convertButton = panel.querySelector(".batchconvert-convert") as HTMLButtonElement;
    const confirmed = deferred<boolean>();
    confirmDialog.mockReturnValueOnce(confirmed.promise);

    convertButton.click();
    await flush();

    // Busy engages before the confirm dialog resolves: buttons are
    // disabled and the overlay is not closable while the user is still
    // looking at the confirm prompt, even though executeBatchConversion
    // hasn't been called yet.
    expect(executeBatchConversion).not.toHaveBeenCalled();
    expect(scanButton.disabled).toBe(true);
    expect(convertButton.disabled).toBe(true);
    dispatchEscape();
    expect(overlayEl()).not.toBeNull();

    confirmed.resolve(false); // user cancels the confirm dialog
    await flush();

    // Cancelling restores the pre-confirm (non-busy) state: no conversion
    // ran, both buttons are enabled again, and the overlay closes normally.
    expect(executeBatchConversion).not.toHaveBeenCalled();
    expect(scanButton.disabled).toBe(false);
    expect(convertButton.disabled).toBe(false);
    dispatchEscape();
    expect(overlayEl()).toBeNull();
  });

  it("overlay_closable_when_not_busy", async () => {
    await openAndScan([entry("convertible", "/a.txt")]);
    expect(overlayEl()).not.toBeNull();
    dispatchEscape();
    expect(overlayEl()).toBeNull();

    // Outside click closes too, from a fresh (unscanned) overlay.
    showBatchConvert();
    await flush();
    expect(overlayEl()).not.toBeNull();
    dispatchOutsideClick();
    expect(overlayEl()).toBeNull();
  });
});

// Issue #116 (P2): a scan that couldn't fully read the folder (a locked
// subdirectory, an entry whose metadata failed) used to come back as a
// report with no sign anything was missed — the user had no way to tell
// an "empty/small report" from "the scan quietly skipped part of the
// tree" before running a destructive convert over it. `scanBatchConversion`
// now returns `scanErrors` alongside `entries`, and the panel must surface
// it: a visible disclosure in the report itself, and a stronger confirm
// message at the moment Convert is actually about to run.
describe("showBatchConvert — incomplete-scan warning (issue #116)", () => {
  afterEach(() => {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    document.querySelector(".batchconvert-overlay")?.remove();
    scanBatchConversion.mockReset();
    executeBatchConversion.mockReset();
    openDialog.mockReset();
    confirmDialog.mockReset();
  });

  function scanErrorsContainer(panel: HTMLElement): HTMLElement {
    return panel.querySelector(".batchconvert-scan-errors-container") as HTMLElement;
  }

  it("stays hidden when the scan was exhaustive (no scanErrors)", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt")]);
    const container = scanErrorsContainer(panel);
    expect(container.hidden).toBe(true);
    expect(container.querySelector("details")).toBeNull();
  });

  it("shows a disclosure naming the count and every unreadable path when scanErrors is non-empty", async () => {
    const panel = await openAndScan(
      [entry("convertible", "/a.txt")],
      [scanError("/some/folder/locked", "Permission denied (os error 13)"), scanError("/some/folder/noexec/hidden.txt")],
    );
    const container = scanErrorsContainer(panel);
    expect(container.hidden).toBe(false);
    const summaryEl = container.querySelector("summary");
    expect(summaryEl?.textContent).toBe(t("batchConvert.scanErrorsSummary", 2));
    const rows = container.querySelectorAll(".batchconvert-scan-errors-row");
    expect(rows).toHaveLength(2);
    expect(container.querySelector(".batchconvert-scan-errors-path")?.textContent).toBe("locked");
    expect(container.querySelector(".batchconvert-scan-errors-message")?.textContent).toBe(
      "Permission denied (os error 13)",
    );
  });

  it("a fresh exhaustive rescan clears a previous scan's error banner", async () => {
    const panel = await openAndScan(
      [entry("convertible", "/a.txt")],
      [scanError("/locked")],
    );
    expect(scanErrorsContainer(panel).hidden).toBe(false);

    scanBatchConversion.mockResolvedValueOnce(report([entry("convertible", "/a.txt")]));
    (panel.querySelector(".batchconvert-scan") as HTMLButtonElement).click();
    await flush();
    expect(scanErrorsContainer(panel).hidden).toBe(true);
  });

  it("invalidating the scan (e.g. an extension-filter edit) hides the error banner along with the rest of the report", async () => {
    const panel = await openAndScan(
      [entry("convertible", "/a.txt")],
      [scanError("/locked")],
    );
    expect(scanErrorsContainer(panel).hidden).toBe(false);

    const extInput = panel.querySelector(".batchconvert-ext") as HTMLInputElement;
    extInput.value = "md";
    extInput.dispatchEvent(new Event("input"));
    expect(scanErrorsContainer(panel).hidden).toBe(true);
  });

  it("a completed convert clears the error banner along with the rest of the report view", async () => {
    const panel = await openAndScan(
      [entry("convertible", "/a.txt")],
      [scanError("/locked")],
    );
    confirmDialog.mockResolvedValue(true);
    executeBatchConversion.mockResolvedValue([{ path: "/a.txt", ok: true, message: "", changedSinceScan: false }]);
    (panel.querySelector(".batchconvert-convert") as HTMLButtonElement).click();
    await flush();
    expect(scanErrorsContainer(panel).hidden).toBe(true);
  });

  it("Convert's confirm dialog uses the plain message when the scan was exhaustive", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt")]);
    confirmDialog.mockResolvedValue(true);
    executeBatchConversion.mockResolvedValue([{ path: "/a.txt", ok: true, message: "", changedSinceScan: false }]);
    (panel.querySelector(".batchconvert-convert") as HTMLButtonElement).click();
    await flush();
    expect(confirmDialog).toHaveBeenCalledWith(
      t("batchConvert.confirmMessage", 1),
      expect.anything(),
    );
  });

  it("Convert's confirm dialog names the scan-error count when the report is incomplete", async () => {
    const panel = await openAndScan(
      [entry("convertible", "/a.txt"), entry("convertible", "/b.txt")],
      [scanError("/locked"), scanError("/other")],
    );
    confirmDialog.mockResolvedValue(true);
    executeBatchConversion.mockResolvedValue([
      { path: "/a.txt", ok: true, message: "", changedSinceScan: false },
      { path: "/b.txt", ok: true, message: "", changedSinceScan: false },
    ]);
    (panel.querySelector(".batchconvert-convert") as HTMLButtonElement).click();
    await flush();
    expect(confirmDialog).toHaveBeenCalledWith(
      t("batchConvert.confirmMessageIncomplete", 2, 2),
      expect.anything(),
    );
  });
});

// Issue #96 (3/3): a same-encoding, same-line-ending "no-op" conversion can
// still canonicalize a legacy non-injective byte sequence (Big5/Shift_JIS/
// GBK) — invisible in the dry-run report before this. `BatchEntry.byteDrift`
// surfaces it; the panel renders a badge next to the status text (mirroring
// comparePreview.ts's malformed-encoding badge — see styles.css's
// .batchconvert-row-drift-badge) and folds a tally into the report summary
// alongside the existing lossy count.
describe("showBatchConvert — byte-drift badge (issue #96 3/3)", () => {
  afterEach(() => {
    // Mirrors the other DOM describe blocks: let the open dialog's own
    // Escape handler clean up its document-level listeners.
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    document.querySelector(".batchconvert-overlay")?.remove();
    scanBatchConversion.mockReset();
    executeBatchConversion.mockReset();
    openDialog.mockReset();
    confirmDialog.mockReset();
  });

  it("renders the badge only on entries flagged byteDrift: true", async () => {
    const panel = await openAndScan([
      entry("alreadyTarget", "/drift.txt", "Big5", true),
      entry("alreadyTarget", "/clean.txt", "Big5", false),
      entry("convertible", "/other.txt", "UTF-8", false),
    ]);
    const rows = panel.querySelectorAll(".batchconvert-row");
    expect(rows).toHaveLength(3);
    expect(rows[0].querySelector(".batchconvert-row-drift-badge")?.textContent).toBe(
      t("batchConvert.byteDriftBadge"),
    );
    expect(rows[1].querySelector(".batchconvert-row-drift-badge")).toBeNull();
    expect(rows[2].querySelector(".batchconvert-row-drift-badge")).toBeNull();
  });

  it("omits the badge entirely when no entry has byte drift", async () => {
    const panel = await openAndScan([entry("alreadyTarget", "/clean.txt", "Big5", false)]);
    expect(panel.querySelector(".batchconvert-row-drift-badge")).toBeNull();
  });

  it("includes a non-empty tooltip on the badge", async () => {
    const panel = await openAndScan([entry("alreadyTarget", "/drift.txt", "Big5", true)]);
    const badge = panel.querySelector(".batchconvert-row-drift-badge") as HTMLElement;
    expect(badge.title.length).toBeGreaterThan(0);
  });

  it("folds the byte-drift tally into the report summary, mirroring the lossy count", async () => {
    const panel = await openAndScan([
      entry("alreadyTarget", "/drift.txt", "Big5", true),
      entry("convertible", "/other.txt", "UTF-8", false),
    ]);
    const summary = panel.querySelector(".batchconvert-summary") as HTMLElement;
    // 1 convertible, 1 alreadyTarget, 0 lossy, 0 undecodable, 0 tooLarge,
    // 1 byteDrift — same positional convention statusLabel's summary
    // already used for the first five counts.
    expect(summary.textContent).toBe(t("batchConvert.summary", 1, 1, 0, 0, 0, 1));
  });

  it("reports a zero byte-drift tally when nothing is flagged", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt", "UTF-8", false)]);
    const summary = panel.querySelector(".batchconvert-summary") as HTMLElement;
    expect(summary.textContent).toBe(t("batchConvert.summary", 1, 0, 0, 0, 0, 0));
  });
});

// Issue #176 (#96 3/3's other half): a `convertible` entry can now carry
// byteDrift: true too — the encoding-axis-unchanged, line-ending-only
// conversion case (src-tauri/src/batch.rs's `classify_file`). Reusing the
// `alreadyTarget` tooltip's "Text unchanged..." wording there would
// misreport a requested line-ending change as an unrequested one, so the
// badge picks a status-specific tooltip key while keeping the same badge
// pill for both.
describe("showBatchConvert — byte-drift badge on convertible entries (issue #176)", () => {
  afterEach(() => {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    document.querySelector(".batchconvert-overlay")?.remove();
    scanBatchConversion.mockReset();
    executeBatchConversion.mockReset();
    openDialog.mockReset();
    confirmDialog.mockReset();
  });

  it("renders the badge on a convertible entry flagged byteDrift: true", async () => {
    const panel = await openAndScan([entry("convertible", "/a.txt", "Big5", true)]);
    const badge = panel.querySelector(".batchconvert-row-drift-badge");
    expect(badge?.textContent).toBe(t("batchConvert.byteDriftBadge"));
  });

  it("never renders the badge on a convertible entry without drift", async () => {
    const panel = await openAndScan([entry("convertible", "/clean.txt", "Big5", false)]);
    expect(panel.querySelector(".batchconvert-row-drift-badge")).toBeNull();
  });

  it("uses the convertible-specific tooltip, distinct from the alreadyTarget wording", async () => {
    const panel = await openAndScan([
      entry("alreadyTarget", "/no-op.txt", "Big5", true),
      entry("convertible", "/le-change.txt", "Big5", true),
    ]);
    const rows = panel.querySelectorAll(".batchconvert-row");
    const alreadyTargetBadge = rows[0].querySelector(
      ".batchconvert-row-drift-badge",
    ) as HTMLElement;
    const convertibleBadge = rows[1].querySelector(
      ".batchconvert-row-drift-badge",
    ) as HTMLElement;
    expect(alreadyTargetBadge.title).toBe(t("batchConvert.byteDriftTooltip"));
    expect(convertibleBadge.title).toBe(t("batchConvert.byteDriftTooltipConvertible"));
    expect(convertibleBadge.title.length).toBeGreaterThan(0);
    expect(convertibleBadge.title).not.toBe(alreadyTargetBadge.title);
  });

  it("folds a convertible entry's byteDrift into the same summary tally as alreadyTarget's", async () => {
    const panel = await openAndScan([
      entry("convertible", "/le-change.txt", "Big5", true),
      entry("convertible", "/clean.txt", "Big5", false),
    ]);
    const summary = panel.querySelector(".batchconvert-summary") as HTMLElement;
    // 2 convertible, 0 alreadyTarget, 0 lossy, 0 undecodable, 0 tooLarge,
    // 1 byteDrift — countByStatus already covers the tally logic itself;
    // this pins that the DOM summary line actually reflects it end to end.
    expect(summary.textContent).toBe(t("batchConvert.summary", 2, 0, 0, 0, 0, 1));
  });
});
