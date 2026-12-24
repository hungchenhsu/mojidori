// Menu shortcuts on Windows.
//
// The menu declares them, but while the page has the keyboard focus, which is
// nearly always, WebView2 receives the keys in its own process. The menu
// never sees them, so the page has to run the command itself. macOS and Linux
// offer keys to the menu first.

export type KeyPress = Pick<
  KeyboardEvent,
  "keyCode" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "getModifierState"
>;

/** Windows virtual key codes of the keys that aren't letters or digits. */
const KEY_CODES: Record<string, number> = { "=": 187, ",": 188, "-": 189 };

/** The command whose shortcut (Tauri syntax, menu.rs `ACCELERATORS`) was
 *  pressed, or null. */
export function commandForKey(
  press: KeyPress,
  shortcuts: readonly (readonly [id: string, accelerator: string])[],
): string | null {
  // AltGr counts as Ctrl+Alt, but types a character.
  if (press.metaKey || press.getModifierState("AltGraph")) return null;
  for (const [id, accelerator] of shortcuts) {
    const modifiers = accelerator.split("+");
    const key = modifiers.pop() ?? "";
    if (
      // Deprecated, but the only property with the code that Windows compares
      // for menus: it follows the keyboard layout, also for Cyrillic ones.
      press.keyCode === (KEY_CODES[key] ?? key.charCodeAt(0)) &&
      press.ctrlKey === modifiers.includes("CmdOrCtrl") &&
      press.altKey === modifiers.includes("Alt") &&
      press.shiftKey === modifiers.includes("Shift")
    ) {
      return id;
    }
  }
  return null;
}

/** The access key of a menu in the menu bar (menu.rs `with_access_key`) that
 *  was pressed with Alt, or null. */
export function menuBarKey(press: KeyPress): string | null {
  if (!press.altKey || press.ctrlKey || press.shiftKey || press.metaKey) return null;
  const key = String.fromCharCode(press.keyCode).toLowerCase();
  return ["f", "e", "v"].includes(key) ? key : null;
}
