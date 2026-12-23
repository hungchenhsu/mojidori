import { describe, expect, it } from "vitest";
import {
  baselineToStore,
  losesUndecodedBytes,
  storedBaseline,
} from "./restoredbaseline";

const fingerprint = { len: 3, modified: { secs: 1, nanos: 2 } };

describe("restored baseline", () => {
  it("survives being stored and restored for a tab with unsaved text", () => {
    const stored = baselineToStore({ dirty: true, malformed: true, fingerprint });
    expect(storedBaseline({ path: "/a.txt", ...stored })).toEqual({
      malformed: true,
      fingerprint,
    });
  });

  it("is not stored for a clean tab", () => {
    expect(baselineToStore({ dirty: false, malformed: true, fingerprint })).toEqual({
      malformed: false,
      fingerprint: null,
    });
  });

  it("is empty for an untitled tab and for a session from an older version", () => {
    const empty = { malformed: false, fingerprint: null };
    expect(storedBaseline({ path: null, fingerprint })).toEqual(empty);
    expect(storedBaseline({ path: "/a.txt" })).toEqual(empty);
  });
});

describe("losesUndecodedBytes", () => {
  it("is true only when a malformed file is saved over itself", () => {
    const same = { oldPath: "/a.txt", path: "/a.txt" };
    expect(losesUndecodedBytes({ malformed: true, ...same })).toBe(true);
    expect(losesUndecodedBytes({ malformed: false, ...same })).toBe(false);
    expect(
      losesUndecodedBytes({ malformed: true, oldPath: "/a.txt", path: "/b.txt" }),
    ).toBe(false);
    expect(
      losesUndecodedBytes({ malformed: true, oldPath: null, path: "/b.txt" }),
    ).toBe(false);
  });
});
