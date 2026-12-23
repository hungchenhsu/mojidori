import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { within } from "./within";

describe("within", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("passes on a result or a failure that comes in time", async () => {
    await expect(within(Promise.resolve(1), 100, "late")).resolves.toBe(1);
    await expect(within(Promise.reject(new Error("no")), 100, "late")).rejects.toThrow("no");
    expect(vi.getTimerCount()).toBe(0);
  });

  it("stops waiting for one that never comes", async () => {
    const result = within(new Promise<number>(() => {}), 100, "late");
    await vi.advanceTimersByTimeAsync(100);
    await expect(result).resolves.toBe("late");
  });
});
