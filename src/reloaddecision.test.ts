import { describe, expect, it } from "vitest";
import { isUnchangedOnDisk, planReload } from "./reloaddecision";

describe("isUnchangedOnDisk", () => {
  const known = { len: 3, modified: { secs: 1, nanos: 2 } };
  const same = { len: 3, modified: { secs: 1, nanos: 2 } };
  const other = { len: 3, modified: { secs: 9, nanos: 2 } };

  it("ignores an event for the same version with unsaved edits or in a large-file window", () => {
    const base = { current: same, known };
    expect(isUnchangedOnDisk({ dirty: true, truncated: false, ...base })).toBe(true);
    expect(isUnchangedOnDisk({ dirty: false, truncated: true, ...base })).toBe(true);
  });

  it("always reads a clean tab again, because a fingerprint can miss a rewrite", () => {
    expect(
      isUnchangedOnDisk({ dirty: false, truncated: false, current: same, known }),
    ).toBe(false);
  });

  it("never ignores a different, unreadable, or unknown version", () => {
    const dirty = { dirty: true, truncated: false };
    expect(isUnchangedOnDisk({ ...dirty, current: other, known })).toBe(false);
    expect(isUnchangedOnDisk({ ...dirty, current: null, known })).toBe(false);
    expect(isUnchangedOnDisk({ ...dirty, current: null, known: null })).toBe(false);
    expect(isUnchangedOnDisk({ ...dirty, current: same, known: null })).toBe(false);
  });
});

describe("planReload", () => {
  const plan = (oldText: string, newText: string, cursor: number, windowed = false) =>
    planReload({ windowed, oldText, newText, cursor });

  it("keeps the buffer when the text is the same", () => {
    expect(plan("abc", "abc", 2)).toEqual({ keepBuffer: true });
  });

  it("keeps the cursor, within the new text", () => {
    expect(plan("abc", "abcd", 2)).toEqual({ keepBuffer: false, cursor: 2 });
    expect(plan("abc", "a", 3)).toEqual({ keepBuffer: false, cursor: 1 });
    expect(plan("abc", "", 3)).toEqual({ keepBuffer: false, cursor: 0 });
  });

  it("doesn't put the cursor inside a surrogate pair", () => {
    expect(plan("abc", "a😀", 2)).toEqual({ keepBuffer: false, cursor: 1 });
    expect(plan("abc", "a😀b", 3)).toEqual({ keepBuffer: false, cursor: 3 });
    expect(plan("abc", "😀😀", 2)).toEqual({ keepBuffer: false, cursor: 2 });
  });

  it("starts a large-file window over, even with the same text", () => {
    expect(plan("abc", "abc", 2, true)).toEqual({ keepBuffer: false, cursor: 0 });
  });
});
