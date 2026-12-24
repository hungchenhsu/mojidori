// Preferences state, application, and the in-window settings dialog.
import { installModal } from "./modal";
import { message as messageDialog } from "@tauri-apps/plugin-dialog";
import type { EditorHandle } from "./editor";
import {
  encodingChoices,
  groupEncodingChoices,
  reopenEncodingChoices,
  type EncodingChoice,
} from "./encodings";
import { normalizeTable } from "./extensionEncodings";
import { effectiveLocale, setLocale, t, type Locale } from "./i18n";
import {
  loadPreferences,
  retitleMenu,
  savePreferences,
  syncThemeMenu,
  type Preferences,
} from "./ipc";
import { createOpQueue } from "./opqueue";

const FALLBACK_FONT = 'ui-monospace, "SF Mono", Menlo, Consolas, monospace';

/** Built-in theme choices: "system" plus two token sets each for a light
 *  and a dark base (see styles.css `html[data-theme]` blocks). Shared by
 *  the Preferences dialog select and the View > Theme menu (menu.rs uses
 *  the same ids prefixed with "theme_"). Labels are localized, so this is a
 *  function — recompute after a locale change. */
export function themeChoices(): { value: string; label: string }[] {
  return [
    { value: "system", label: t("preferences.themeSystem") },
    { value: "light", label: t("preferences.themeLight") },
    { value: "dark", label: t("preferences.themeDark") },
    { value: "paper", label: t("preferences.themePaper") },
    { value: "dusk", label: t("preferences.themeDusk") },
  ];
}

/** Language preference choices. "System" is localized (it's a UI concept,
 *  like the theme's "Follow system"); "English", "繁體中文", "日本語", and
 *  "简体中文" are language endonyms and intentionally not translated — the
 *  same convention used by every OS language picker, so a user can always
 *  find their language regardless of the UI's current language. */
export function languageChoices(): { value: string; label: string }[] {
  return [
    { value: "system", label: t("preferences.langSystemOption") },
    { value: "en", label: "English" },
    { value: "zh-TW", label: "繁體中文" },
    { value: "ja", label: "日本語" },
    { value: "zh-CN", label: "简体中文" },
  ];
}

let current: Preferences = {
  fontFamily: "",
  fontSize: 13,
  theme: "system",
  language: "system",
  defaultEncoding: "UTF-8",
  defaultBom: false,
  wordWrap: true,
  showInvisibles: false,
  // Default on, unlike showInvisibles: indent guides are a subtle
  // alignment aid (industry convention across VS Code, Sublime, and
  // JetBrains is on-by-default), whereas rendering raw whitespace glyphs
  // is visually noisier and better opt-in.
  indentGuides: true,
  // Default on too, but for a different reason than indentGuides: this is
  // a trust/security signal (bidi-control/
  // zero-width character highlighting), not a convenience aid, so it
  // should be visible without the user having to know to opt in.
  suspiciousChars: true,
  // Fallback tab width — used only when per-buffer
  // indentation detection can't confidently infer one (see editor.ts
  // `detectIndentationOf`/`setIndentation`); 4 matches the common default
  // across editors (VS Code, Sublime, JetBrains) and prefs.rs's own default.
  // No Preferences-dialog control for this yet (detection covers
  // the common case), so it only ever
  // changes by hand-editing preferences.json.
  indentWidth: 4,
  extensionEncodings: [],
  trimTrailingWhitespaceOnSave: false,
};

let editorRef: EditorHandle | null = null;
const systemDark = window.matchMedia("(prefers-color-scheme: dark)");

export function preferences(): Preferences {
  return current;
}

function applyFont(): void {
  const root = document.documentElement;
  root.style.setProperty(
    "--editor-font-family",
    current.fontFamily.trim() === "" ? FALLBACK_FONT : current.fontFamily,
  );
  root.style.setProperty("--editor-font-size", `${current.fontSize}px`);
}

function applyTheme(): void {
  const root = document.documentElement;
  // Colors are CSS-variable driven (see styles.css), so there is nothing to
  // push into the editor here — the token cascade handles both the OS
  // media query and this explicit override automatically.
  if (current.theme === "system") {
    delete root.dataset.theme;
  } else {
    root.dataset.theme = current.theme;
  }
}

/** Resolve `current.language` to an effective `Locale`, apply it (updates
 *  `t()` output and `<html lang>`), and best-effort ask the native menu to
 *  relabel itself. Returns the resolved locale. */
function applyLanguage(): Locale {
  const locale = effectiveLocale(current.language);
  setLocale(locale);
  document.documentElement.lang = locale;
  void retitleMenu(locale).catch(() => {
    // Best-effort; the frontend UI is already correct either way.
  });
  return locale;
}

function applyAll(): void {
  applyFont();
  applyTheme();
  const locale = applyLanguage();
  editorRef?.setLineWrapping(current.wordWrap);
  editorRef?.setShowInvisibles(current.showInvisibles);
  editorRef?.setIndentGuides(current.indentGuides);
  editorRef?.setSuspiciousChars(current.suspiciousChars);
  editorRef?.setLocale(locale);
}

/** Serializes every on-disk preferences write (v0.7, following PR
 *  #270's recentOps pattern in main.ts): savePreferences's IPC calls can
 *  resolve out of order, so an in-flight write from an earlier toggle
 *  finishing after a later one's would overwrite preferences.json with a
 *  stale snapshot. One queue for the whole module — the ambient toggles
 *  below and the Preferences dialog's Save button all go through it, so
 *  none of them can race any other. */
const prefsOps = createOpQueue();

/** Snapshot `current` and enqueue its persistence, serialized through
 *  prefsOps; returns the write's own promise. `current` is a single
 *  mutable object the mutators below update in place, so it's cloned
 *  *here* — synchronously, before enqueueing — rather than read again
 *  once the queue gets to this op: by then a later mutator may already
 *  have changed it further, and this write must persist what was current
 *  when *this* call happened, not whatever current has drifted into
 *  (mirrors sessionpersist.ts's collect-at-call-time requirement). Shared
 *  by every mutator and the dialog's Save handler so all writes share one
 *  queue; callers that must surface a failure (the dialog) await and
 *  catch it, the ambient toggles fire-and-forget it. */
function persistPreferences(): Promise<void> {
  const snapshot = structuredClone(current);
  return prefsOps.enqueue(() => savePreferences(snapshot));
}

const FONT_SIZE_MIN = 9;
const FONT_SIZE_MAX = 32;
const FONT_SIZE_DEFAULT = 13;

/** Adjust the editor font size by delta (0 resets) and persist. */
export function adjustFontSize(delta: number): void {
  current.fontSize =
    delta === 0
      ? FONT_SIZE_DEFAULT
      : Math.min(Math.max(current.fontSize + delta, FONT_SIZE_MIN), FONT_SIZE_MAX);
  applyFont();
  void persistPreferences().catch(() => {
    // Best-effort persistence; the in-memory setting still applies.
  });
}

/** Toggle word wrap (driven by the View menu check item) and persist. */
export function toggleWordWrap(): void {
  current.wordWrap = !current.wordWrap;
  editorRef?.setLineWrapping(current.wordWrap);
  void persistPreferences().catch(() => {
    // Best-effort persistence; the in-memory setting still applies.
  });
}

/** Toggle showing invisible characters (driven by the View menu check
 *  item) and persist. */
export function toggleShowInvisibles(): void {
  current.showInvisibles = !current.showInvisibles;
  editorRef?.setShowInvisibles(current.showInvisibles);
  void persistPreferences().catch(() => {
    // Best-effort persistence; the in-memory setting still applies.
  });
}

/** Toggle indent-guide vertical lines (driven by the View menu check
 *  item) and persist. */
export function toggleIndentGuides(): void {
  current.indentGuides = !current.indentGuides;
  editorRef?.setIndentGuides(current.indentGuides);
  void persistPreferences().catch(() => {
    // Best-effort persistence; the in-memory setting still applies.
  });
}

/** Toggle inline highlighting of the suspicious/invisible character audit
 *  (driven by the View menu check item) and
 *  persist. Only affects the inline highlight — the status-bar count is
 *  independent (see main.ts `computeAndShowSuspiciousChars`). */
export function toggleSuspiciousChars(): void {
  current.suspiciousChars = !current.suspiciousChars;
  editorRef?.setSuspiciousChars(current.suspiciousChars);
  void persistPreferences().catch(() => {
    // Best-effort persistence; the in-memory setting still applies.
  });
}

/** Set the theme (driven by the View > Theme menu radio group or the
 *  Preferences dialog), apply it, persist it, and sync the native menu's
 *  checkmarks so the two entry points never disagree. */
export function setTheme(theme: string): void {
  current.theme = theme;
  applyTheme();
  void persistPreferences().catch(() => {
    // Best-effort persistence; the in-memory setting still applies.
  });
  void syncThemeMenu(theme).catch(() => {
    // Best-effort menu sync; the applied theme is still correct.
  });
}

export async function initPreferences(editor: EditorHandle): Promise<void> {
  editorRef = editor;
  try {
    current = await loadPreferences();
  } catch {
    // Fall back to defaults; preferences must never block startup.
  }
  try {
    applyAll();
  } catch (error) {
    // Same reason: without this, no tab would be restored.
    console.error("Applying preferences failed:", error);
  }
  systemDark.addEventListener("change", () => {
    if (current.theme === "system") applyTheme();
  });
}

function row(label: string, control: HTMLElement): HTMLElement {
  const wrapper = document.createElement("label");
  wrapper.className = "prefs-row";
  const text = document.createElement("span");
  text.textContent = label;
  wrapper.appendChild(text);
  wrapper.appendChild(control);
  return wrapper;
}

/** `group` is optional and unused by themeChoices()/languageChoices() (they
 *  render as a flat list exactly as before); the two encoding selects below
 *  pass it to get `<optgroup>` sections via the native browser mechanism. */
function select(options: { label: string; value: string; group?: string }[]): HTMLSelectElement {
  const el = document.createElement("select");
  const groups = new Map<string, HTMLOptGroupElement>();
  for (const option of options) {
    const opt = document.createElement("option");
    opt.value = option.value;
    opt.textContent = option.label;
    if (option.group === undefined) {
      el.appendChild(opt);
      continue;
    }
    let group = groups.get(option.group);
    if (!group) {
      group = document.createElement("optgroup");
      group.label = option.group;
      groups.set(option.group, group);
      el.appendChild(group);
    }
    group.appendChild(opt);
  }
  return el;
}

/** Flattens `groupEncodingChoices(choices)` into `select()`'s option shape,
 *  carrying each group's localized label along for the `<optgroup>`.
 *  `toValue` lets callers encode extra state into the option value (the
 *  default-encoding-for-new-files select below packs `withBom` alongside
 *  the encoding name) without duplicating the grouping/flattening here. */
function encodingSelectOptions(
  choices: EncodingChoice[],
  toValue: (choice: EncodingChoice) => string = (choice) => choice.value,
): { label: string; value: string; group: string }[] {
  return groupEncodingChoices(choices).flatMap((group) =>
    group.choices.map((choice) => ({
      label: choice.label,
      value: toValue(choice),
      group: group.label,
    })),
  );
}

/** Build the "Per-extension encodings" editor: a small table of
 *  extension + encoding rows with remove buttons and an Add button.
 *  `read()` returns the rows as currently edited (normalization and
 *  dedupe happen on save, in extensionEncodings.ts `normalizeTable`). */
function extensionTable(initial: [string, string][]): {
  element: HTMLElement;
  read: () => { extension: string; encoding: string }[];
} {
  const section = document.createElement("div");
  section.className = "prefs-ext-section";

  const heading = document.createElement("div");
  heading.className = "prefs-ext-heading";
  heading.textContent = t("preferences.extHeading");
  section.appendChild(heading);

  const hint = document.createElement("div");
  hint.className = "prefs-ext-hint";
  hint.textContent = t("preferences.extHint");
  section.appendChild(hint);

  const rows = document.createElement("div");
  rows.className = "prefs-ext-rows";
  section.appendChild(rows);

  const addRow = (extension: string, encoding: string): void => {
    const row = document.createElement("div");
    row.className = "prefs-ext-row";

    const ext = document.createElement("input");
    ext.type = "text";
    ext.className = "prefs-ext-name";
    ext.placeholder = t("preferences.extPlaceholder");
    ext.setAttribute("aria-label", t("preferences.extLabel"));
    ext.value = extension;

    const enc = select(encodingSelectOptions(reopenEncodingChoices()));
    enc.className = "prefs-ext-encoding";
    enc.setAttribute("aria-label", t("docinfo.labelEncoding"));
    enc.value = encoding;
    if (enc.selectedIndex < 0) enc.selectedIndex = 0;

    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "prefs-ext-remove";
    remove.textContent = "✕";
    remove.title = t("preferences.extRemoveTitle");
    remove.setAttribute("aria-label", remove.title);
    remove.addEventListener("click", () => row.remove());

    row.appendChild(ext);
    row.appendChild(enc);
    row.appendChild(remove);
    rows.appendChild(row);
  };

  for (const [extension, encoding] of initial) addRow(extension, encoding);

  const add = document.createElement("button");
  add.type = "button";
  add.className = "prefs-ext-add";
  add.textContent = t("preferences.extAdd");
  add.addEventListener("click", () => {
    addRow("", "UTF-8");
    const inputs = rows.querySelectorAll<HTMLInputElement>(".prefs-ext-name");
    inputs[inputs.length - 1]?.focus();
  });
  section.appendChild(add);

  return {
    element: section,
    read: () =>
      [...rows.querySelectorAll<HTMLElement>(".prefs-ext-row")].map((row) => ({
        extension:
          row.querySelector<HTMLInputElement>(".prefs-ext-name")?.value ?? "",
        encoding:
          row.querySelector<HTMLSelectElement>(".prefs-ext-encoding")?.value ??
          "",
      })),
  };
}

/** A titled group of rows in the Preferences dialog. */
function section(heading: string, ...children: HTMLElement[]): HTMLElement {
  const group = document.createElement("section");
  group.className = "prefs-section";
  const title = document.createElement("h3");
  title.className = "prefs-section-title";
  title.textContent = heading;
  group.append(title, ...children);
  return group;
}

/** A row whose control is a checkbox: checkbox first, then its label, the
 *  platform-conventional order (unlike the label/control pairs above).
 *  `caption`, when given, renders as a muted line below — used for a
 *  preference whose effect has a scope limit worth surfacing up front
 *  rather than only in docs (see
 *  preferences.trimTrailingWhitespaceOnSaveHint's call site). */
function checkboxRow(label: string, control: HTMLInputElement, caption?: string): HTMLElement {
  const wrapper = document.createElement("div");
  wrapper.className = "prefs-check";
  const line = document.createElement("label");
  line.className = "prefs-check-row";
  const text = document.createElement("span");
  text.textContent = label;
  line.append(control, text);
  wrapper.appendChild(line);
  if (caption !== undefined) {
    const hint = document.createElement("div");
    hint.className = "prefs-row-hint";
    hint.textContent = caption;
    wrapper.appendChild(hint);
  }
  return wrapper;
}

/** Theme picker: one radio per theme, each drawn as a miniature window in
 *  that theme's own colors. The swatch markup sets `data-theme` on itself,
 *  and styles.css scopes every theme's token block to
 *  `.theme-swatch[data-theme=...]` as well as `html[data-theme=...]`, so a
 *  swatch is painted from the same tokens as the real theme — no second
 *  copy of any color. "System" shows light and dark halves. */
function themePicker(selected: string): { element: HTMLElement; value: () => string } {
  const group = document.createElement("div");
  group.className = "prefs-theme-picker";
  group.setAttribute("role", "radiogroup");
  group.setAttribute("aria-label", t("preferences.theme"));
  const name = "prefs-theme";

  const preview = (theme: string): HTMLElement => {
    const swatch = document.createElement("span");
    swatch.className = "theme-swatch";
    swatch.dataset.theme = theme;
    swatch.setAttribute("aria-hidden", "true");
    const bar = document.createElement("span");
    bar.className = "theme-swatch-bar";
    const line1 = document.createElement("span");
    line1.className = "theme-swatch-line theme-swatch-accent";
    const line2 = document.createElement("span");
    line2.className = "theme-swatch-line";
    const line3 = document.createElement("span");
    line3.className = "theme-swatch-line theme-swatch-short";
    swatch.append(bar, line1, line2, line3);
    return swatch;
  };

  for (const choice of themeChoices()) {
    const option = document.createElement("label");
    option.className = "prefs-theme-option";
    const radio = document.createElement("input");
    radio.type = "radio";
    radio.name = name;
    radio.value = choice.value;
    radio.checked = choice.value === selected;
    const art = document.createElement("span");
    art.className = "prefs-theme-art";
    if (choice.value === "system") {
      art.classList.add("prefs-theme-art-split");
      art.append(preview("light"), preview("dark"));
    } else {
      art.append(preview(choice.value));
    }
    const caption = document.createElement("span");
    caption.className = "prefs-theme-label";
    caption.textContent = choice.label;
    option.append(radio, art, caption);
    group.appendChild(option);
  }
  // An unknown stored value (shouldn't happen; loadPreferences validates)
  // still leaves exactly one option checked.
  if (!group.querySelector("input:checked")) {
    group.querySelector<HTMLInputElement>("input")!.checked = true;
  }
  return {
    element: group,
    value: () => group.querySelector<HTMLInputElement>("input:checked")!.value,
  };
}

export function showPreferencesDialog(): void {
  if (document.querySelector(".prefs-overlay")) return;

  const overlay = document.createElement("div");
  overlay.className = "prefs-overlay";
  const dialog = document.createElement("div");
  dialog.className = "prefs-dialog";

  const title = document.createElement("h2");
  title.id = "prefs-title";
  title.textContent = t("preferences.title");
  dialog.appendChild(title);

  const theme = themePicker(current.theme);

  const language = select(languageChoices());
  language.value = current.language;
  if (language.selectedIndex < 0) language.selectedIndex = 0;

  const fontFamily = document.createElement("input");
  fontFamily.type = "text";
  fontFamily.placeholder = t("preferences.editorFontPlaceholder");
  fontFamily.value = current.fontFamily;

  const fontSize = document.createElement("input");
  fontSize.type = "number";
  fontSize.min = "9";
  fontSize.max = "32";
  fontSize.value = String(current.fontSize);

  const encoding = select(
    encodingSelectOptions(encodingChoices(), (e) => `${e.value} ${e.withBom}`),
  );
  encoding.value = `${current.defaultEncoding} ${current.defaultBom}`;
  if (encoding.selectedIndex < 0) encoding.selectedIndex = 0;

  const trimTrailingWhitespaceOnSave = document.createElement("input");
  trimTrailingWhitespaceOnSave.type = "checkbox";
  trimTrailingWhitespaceOnSave.checked = current.trimTrailingWhitespaceOnSave;

  const extensions = extensionTable(current.extensionEncodings);

  const body = document.createElement("div");
  body.className = "prefs-body";
  body.append(
    section(t("preferences.sectionAppearance"), theme.element, row(t("preferences.language"), language)),
    section(
      t("preferences.sectionEditor"),
      row(t("preferences.editorFont"), fontFamily),
      row(t("preferences.fontSize"), fontSize),
    ),
    section(
      t("preferences.sectionFiles"),
      row(t("preferences.encodingForNewFiles"), encoding),
      checkboxRow(
        t("preferences.trimTrailingWhitespaceOnSave"),
        trimTrailingWhitespaceOnSave,
        t("preferences.trimTrailingWhitespaceOnSaveHint"),
      ),
      extensions.element,
    ),
  );
  dialog.appendChild(body);

  const buttons = document.createElement("div");
  buttons.className = "prefs-buttons";
  const cancel = document.createElement("button");
  cancel.textContent = t("preferences.cancel");
  const save = document.createElement("button");
  save.textContent = t("preferences.save");
  save.className = "prefs-save";
  buttons.appendChild(cancel);
  buttons.appendChild(save);
  dialog.appendChild(buttons);

  const close = (): void => {
    document.removeEventListener("keydown", onKey);
    overlay.remove();
  };
  const onKey = (event: KeyboardEvent): void => {
    if (event.key === "Escape") close();
  };
  cancel.addEventListener("click", close);
  save.addEventListener("click", async () => {
    const [encValue, encBom] = encoding.value.split(" ");
    const size = Number.parseInt(fontSize.value, 10);
    current = {
      fontFamily: fontFamily.value,
      fontSize: Number.isFinite(size) ? Math.min(Math.max(size, 9), 32) : 13,
      theme: theme.value(),
      language: language.value,
      defaultEncoding: encValue,
      defaultBom: encBom === "true",
      wordWrap: current.wordWrap,
      showInvisibles: current.showInvisibles,
      indentGuides: current.indentGuides,
      suspiciousChars: current.suspiciousChars,
      indentWidth: current.indentWidth,
      extensionEncodings: normalizeTable(extensions.read()),
      trimTrailingWhitespaceOnSave: trimTrailingWhitespaceOnSave.checked,
    };
    // Applied immediately regardless of persistence outcome, same as the
    // ambient font/theme toggles elsewhere in this file — the live UI
    // already reflects `current`, so this part can't lie to the user.
    applyAll();
    void syncThemeMenu(current.theme).catch(() => {
      // Best-effort menu sync; the applied theme is still correct.
    });
    try {
      await persistPreferences();
    } catch (error) {
      // Unlike the ambient toggles' fire-and-forget persistPreferences
      // calls, closing here would tell the user their changes are saved
      // when they are not — keep the dialog open so they can see the
      // failure and retry Save, or Cancel/Escape out (v0.6 V2
      // IPC-error-surfacing audit #4). Still through prefsOps like every
      // other write (v0.7), so this can't race an ambient toggle
      // either.
      await messageDialog(String(error), {
        title: t("dialog.preferencesSaveFailedTitle"),
        kind: "error",
      });
      return;
    }
    close();
  });
  document.addEventListener("keydown", onKey);

  overlay.appendChild(dialog);
  document.body.appendChild(overlay);
  installModal(overlay, dialog, { labelledBy: title });
  theme.element.querySelector<HTMLInputElement>("input:checked")!.focus();
}
