import { act } from "react";

type Check = (condition: unknown, message: string) => void;
type Invoke = (command: string, args?: unknown, options?: unknown) => Promise<unknown>;

const CHINESE = { tag: "zh-Hans-CN", name: "中文(简体，中国)" };
const ENGLISH = { tag: "en-US", name: "English (United States)" };

export async function checkReadLanguages(check: Check) {
  const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } }).__TAURI_INTERNALS__;
  const mocked = internals.invoke;
  let status: unknown = { installed: [CHINESE], latin: null, latinMissing: true };
  let opened = 0;
  internals.invoke = (command, args, options) => {
    if (command === "ocr_language_status") return Promise.resolve(status);
    if (command === "ocr_open_language_settings") {
      opened += 1;
      return Promise.resolve(null);
    }
    return mocked(command, args, options);
  };
  const row = () => [...document.querySelectorAll<HTMLElement>(".settings-row")].find((found) => found.querySelector(".settings-row__title")?.textContent === "识别语言");
  const description = () => row()?.querySelector(".settings-row__description")?.textContent ?? "";
  const button = () => row()?.querySelector<HTMLButtonElement>(".settings-link-button");
  const refresh = async () => {
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
      await new Promise((resolve) => setTimeout(resolve, 30));
    });
  };
  try {
    check(row() && !button(), "Screenshot settings have a Recognition languages row, with no button before the languages are known");
    await refresh();
    check(description().includes("现在装了：中文(简体，中国)。") && description().includes("没有英语") && description().includes("语言和区域"), "With only a Chinese recognizer the row says English is missing and where to add it");
    await act(async () => { button()?.click(); });
    check(button()?.textContent === "打开语言设置" && opened === 1, "Its button opens the Windows language settings");
    status = { installed: [CHINESE, ENGLISH], latin: ENGLISH.tag, latinMissing: false };
    await refresh();
    check(description().includes("整行的英文交给「English (United States)」认") && !description().includes("没有英语") && !button(), "Coming back with English installed, the row names the recognizer and drops the button");
    status = { installed: [], latin: null, latinMissing: false };
    await refresh();
    check(description().includes("一种也没装") && button(), "With no recognizer at all the row says so and offers the Windows language settings");
  } finally {
    internals.invoke = mocked;
  }
}
