import { afterEach, expect, it, vi } from "vitest";
import { confirmDialog } from "./confirm";
import { setLocale } from "./i18n";

const confirm = vi.hoisted(() => vi.fn(() => Promise.resolve(true)));
vi.mock("@tauri-apps/plugin-dialog", () => ({ confirm }));

afterEach(() => setLocale("en"));

it("labels both buttons in the app's language", async () => {
  setLocale("zh-TW");
  await confirmDialog("?", { okLabel: "重新載入" });
  expect(confirm).toHaveBeenLastCalledWith("?", {
    okLabel: "重新載入",
    cancelLabel: "取消",
  });
  await confirmDialog("?", { okLabel: "更新", cancelLabel: "稍後" });
  expect(confirm).toHaveBeenLastCalledWith("?", {
    okLabel: "更新",
    cancelLabel: "稍後",
  });
});
