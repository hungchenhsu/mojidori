import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { commandForKey, menuBarKey, type KeyPress } from "./shortcuts";

const press = (keyCode: number, modifiers = ""): KeyPress => ({
  keyCode,
  ctrlKey: modifiers.includes("C"),
  altKey: modifiers.includes("A"),
  shiftKey: modifiers.includes("S"),
  metaKey: modifiers.includes("M"),
  getModifierState: (key) => key === "AltGraph" && modifiers.includes("G"),
});
const code = (letter: string) => letter.charCodeAt(0);

// The real table, so that a key this module can't handle fails here.
const menu = readFileSync(resolve(process.cwd(), "src-tauri/src/menu.rs"), "utf8");
const table = menu.slice(menu.indexOf("const ACCELERATORS"));
const commands = [
  ...table.slice(0, table.indexOf("];")).matchAll(/\("(\w+)", "([^"]+)"\)/g),
].map(([, id, accelerator]) => [id, accelerator] as const);

describe("commandForKey", () => {
  it("finds the command for a shortcut", () => {
    expect(commandForKey(press(code("S"), "C"), commands)).toBe("save");
    expect(commandForKey(press(code("S"), "CS"), commands)).toBe("save_as");
    expect(commandForKey(press(code("P"), "CA"), commands)).toBe("print");
    expect(commandForKey(press(code("Z"), "A"), commands)).toBe("word_wrap");
    expect(commandForKey(press(187, "C"), commands)).toBe("zoom_in");
    expect(commandForKey(press(189, "C"), commands)).toBe("zoom_out");
    expect(commandForKey(press(code("0"), "C"), commands)).toBe("zoom_reset");
    expect(commandForKey(press(188, "C"), commands)).toBe("preferences");
  });

  it("leaves typing and other shortcuts alone", () => {
    expect(commandForKey(press(code("S")), commands)).toBeNull();
    expect(commandForKey(press(code("S"), "S"), commands)).toBeNull();
    expect(commandForKey(press(code("C"), "C"), commands)).toBeNull();
    expect(commandForKey(press(code("Z"), "C"), commands)).toBeNull();
    expect(commandForKey(press(code("S"), "CM"), commands)).toBeNull();
    expect(commandForKey(press(code("P"), "CAG"), commands)).toBeNull();
  });

  it("knows every key and modifier in the menu's table", () => {
    expect(commands.length).toBeGreaterThan(15);
    for (const [, accelerator] of commands) {
      expect(accelerator).toMatch(/^(CmdOrCtrl\+)?(Alt\+)?(Shift\+)?[A-Z0-9=,-]$/);
    }
  });
});

describe("menuBarKey", () => {
  it("knows the access keys of the menu bar, with Alt alone", () => {
    expect(menuBarKey(press(code("F"), "A"))).toBe("f");
    expect(menuBarKey(press(code("E"), "A"))).toBe("e");
    expect(menuBarKey(press(code("V"), "A"))).toBe("v");
    expect(menuBarKey(press(code("Z"), "A"))).toBeNull();
    expect(menuBarKey(press(code("F")))).toBeNull();
    expect(menuBarKey(press(code("F"), "CA"))).toBeNull();
  });
});
