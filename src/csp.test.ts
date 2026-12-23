// The parts of the style nonce (#314) that must fit together: without one of
// them the editor loses its colors and layout, but only in a packaged build.
import { readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const read = (path: string) => readFileSync(resolve(process.cwd(), path), "utf8");

describe("content security policy", () => {
  const { csp } = JSON.parse(read("src-tauri/tauri.conf.json")).app.security;

  it("allows no inline scripts or styles", () => {
    expect(JSON.stringify(csp)).not.toContain("unsafe-");
  });

  it("has an element that carries the nonce to the editor", () => {
    expect(read("index.html")).toContain('<style id="csp-nonce">');
    expect(read("src/editor.ts")).toMatch(/querySelector[^;]*"#csp-nonce"/);
    expect(read("src/editor.ts")).toContain("EditorView.cspNonce.of(");
  });

  // The development build allows these, so they would only fail once packaged.
  it("has no style attributes, which a nonce can't allow", () => {
    const sources = readdirSync("src").filter(
      (name) => name.endsWith(".ts") && !name.endsWith(".test.ts"),
    );
    for (const path of ["index.html", ...sources.map((name) => `src/${name}`)]) {
      expect(read(path), path).not.toMatch(/\sstyle=["']|setAttribute\(["']style["']/);
    }
  });
});
