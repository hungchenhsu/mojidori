// The parts of the style nonce (#314) that must fit together: without one of
// them the editor loses its colors and layout, but only in a packaged build.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const read = (path: string) => readFileSync(resolve(process.cwd(), path), "utf8");

describe("content security policy", () => {
  const { csp } = JSON.parse(read("src-tauri/tauri.conf.json")).app.security;

  it("allows no inline scripts or styles", () => {
    expect(JSON.stringify(csp)).not.toContain("unsafe-");
  });

  it("has an element that carries the nonce to the editor", () => {
    expect(read("index.html")).toMatch(/<style id="csp-nonce">\s*\S/);
    expect(read("index.html")).not.toMatch(/\sstyle="/);
  });
});
