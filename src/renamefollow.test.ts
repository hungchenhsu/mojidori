import { describe, expect, it, vi } from "vitest";
import { confirmRename } from "./renamefollow";

const answers = (...list: (string | null | Error)[]) =>
  vi.fn(async () => {
    const next = list.shift() ?? null;
    if (next instanceof Error) throw next;
    return next;
  });

describe("confirmRename", () => {
  it("reports a rename that lasts", async () => {
    await expect(confirmRename("/a", answers("/b", "/b"), 0)).resolves.toBe("/b");
  });

  it("asks only once when the file is still there or was deleted", async () => {
    const lookUp = answers(null);
    await expect(confirmRename("/a", lookUp, 0)).resolves.toBeNull();
    expect(lookUp).toHaveBeenCalledTimes(1);
  });

  it("ignores a save that renames the old file first", async () => {
    await expect(confirmRename("/a", answers("/a.save", null), 0)).resolves.toBeNull();
  });

  it("looks once for several reports of one rename", async () => {
    const lookUp = answers("/b", "/b", "/b", "/b");
    const [first, second] = await Promise.all([
      confirmRename("/a", lookUp, 0),
      confirmRename("/a", lookUp, 0),
    ]);
    expect([first, second]).toEqual(["/b", "/b"]);
    expect(lookUp).toHaveBeenCalledTimes(2);
    // Not remembered beyond that.
    await expect(confirmRename("/a", lookUp, 0)).resolves.toBe("/b");
  });

  it("ignores a file that is renamed again meanwhile, and failures", async () => {
    await expect(confirmRename("/a", answers("/b", "/c"), 0)).resolves.toBeNull();
    await expect(confirmRename("/a", answers(new Error("x")), 0)).resolves.toBeNull();
    await expect(confirmRename("/a", answers("/b", new Error("x")), 0)).resolves.toBeNull();
  });
});
