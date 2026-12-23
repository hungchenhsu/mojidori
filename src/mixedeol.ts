// Asks which line ending to use before the first save of a file that mixes
// them: the buffer only knows line breaks, so saving makes them all the same.
import { installModal } from "./modal";
import { t } from "./i18n";
import type { LineEndingDistribution } from "./ipc";

export type LineEndingChoice = "LF" | "CRLF";

/** The line ending most lines of the file have, if it is one we offer. */
export function commonLineEnding(
  dist: Pick<LineEndingDistribution, "lf" | "crlf" | "cr">,
): LineEndingChoice | null {
  if (dist.lf > dist.crlf && dist.lf >= dist.cr) return "LF";
  if (dist.crlf > dist.lf && dist.crlf >= dist.cr) return "CRLF";
  return null;
}

/** Null means cancelled. `common` is only a hint; without it, both choices
 *  are shown without one. */
export function showMixedLineEndingChoice(
  title: string,
  common: LineEndingChoice | null,
): Promise<LineEndingChoice | null> {
  return new Promise((resolve) => {
    const overlay = document.createElement("div");
    overlay.className = "confirm-overlay";
    const dialog = document.createElement("div");
    dialog.className = "confirm-dialog";

    const message = document.createElement("p");
    message.textContent = t("dialog.mixedLineEndingMessage", title);
    dialog.appendChild(message);
    if (common !== null) {
      const hint = document.createElement("p");
      hint.textContent = t("dialog.mixedLineEndingHint", common);
      dialog.appendChild(hint);
    }

    const buttons = document.createElement("div");
    buttons.className = "confirm-buttons";
    const finish = (choice: LineEndingChoice | null): void => {
      document.removeEventListener("keydown", onKey, true);
      overlay.remove();
      resolve(choice);
    };
    const make = (label: string, choice: LineEndingChoice | null) => {
      const button = document.createElement("button");
      button.textContent = label;
      button.addEventListener("click", () => finish(choice));
      buttons.appendChild(button);
      return button;
    };
    const cancel = make(t("confirm.cancel"), null);
    make(t("dialog.mixedLineEndingLf"), "LF");
    make(t("dialog.mixedLineEndingCrlf"), "CRLF");

    const onKey = (event: KeyboardEvent): void => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      finish(null);
    };
    document.addEventListener("keydown", onKey, true);

    dialog.appendChild(buttons);
    overlay.appendChild(dialog);
    document.body.appendChild(overlay);
    installModal(overlay, dialog, { role: "alertdialog", labelledBy: message });
    cancel.focus();
  });
}
