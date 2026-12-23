import { describe, expect, it } from "vitest";
import { createStartupGate, loadSessionDocs } from "./startupgate";

describe("createStartupGate", () => {
  it("holds waiters until it opens, and lets later ones straight through", async () => {
    const gate = createStartupGate();
    const log: string[] = [];
    const early = gate.opened.then(() => log.push("early"));
    await Promise.resolve();
    expect(gate.isOpen).toBe(false);
    expect(log).toEqual([]);

    gate.open();
    expect(gate.isOpen).toBe(true);
    await early;
    await gate.opened;
    expect(log).toEqual(["early"]);
  });
});

describe("loadSessionDocs", () => {
  it("returns nothing until every entry has loaded", async () => {
    let release!: (doc: string) => void;
    const slow = new Promise<string>((resolve) => {
      release = resolve;
    });
    let settled = false;
    const loading = loadSessionDocs(["a", "slow"], 0, (file) =>
      file === "slow" ? slow : Promise.resolve(file),
    ).then((result) => {
      settled = true;
      return result;
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(settled).toBe(false);
    release("slow");
    expect((await loading).docs).toEqual(["a", "slow"]);
  });

  it("keeps the active document when an earlier entry is gone", async () => {
    const result = await loadSessionDocs(["gone", "a", "b"], 1, (file) =>
      file === "gone" ? Promise.reject(new Error("ENOENT")) : Promise.resolve(file),
    );
    expect(result).toEqual({ docs: ["a", "b"], active: "a" });
  });

  it("reports no active document when that entry could not be restored", async () => {
    const result = await loadSessionDocs(["a", "gone"], 1, (file) =>
      Promise.resolve(file === "gone" ? null : file),
    );
    expect(result).toEqual({ docs: ["a"], active: null });
  });
});
