import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

type Association = { ext: string[] };
const associations = (file: string): Association[] =>
  JSON.parse(readFileSync(resolve(process.cwd(), "src-tauri", file), "utf8")).bundle
    .fileAssociations;

const everywhere = associations("tauri.conf.json");
const macOS = associations("tauri.macos.conf.json");

// Tauri adds a system type (LSItemContentTypes) to an entry with one of these
// extensions. macOS then ignores the extensions of that entry, so Finder did
// not offer the app for a .toml file declared next to .json. The macOS file
// replaces the whole list to keep the two kinds apart.
const WITH_SYSTEM_TYPE = ["txt", "json", "xml", "html", "htm", "rtf"];

describe("file associations", () => {
  it("are the same extensions on macOS as elsewhere", () => {
    const extensions = (list: Association[]) => list.flatMap(({ ext }) => ext).sort();
    expect(extensions(macOS)).toEqual(extensions(everywhere));
  });

  it("don't mix extensions with and without a system type on macOS", () => {
    for (const { ext } of macOS) {
      const typed = ext.filter((name) => WITH_SYSTEM_TYPE.includes(name));
      expect([0, ext.length]).toContain(typed.length);
    }
  });
});
