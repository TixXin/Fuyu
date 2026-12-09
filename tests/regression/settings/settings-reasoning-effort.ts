import { act } from "react";
import { until } from "../shared/pollUntil";
import { translateCalls } from "../shared/settingsMocks";

type Check = (condition: unknown, message: string) => void;

const row = (title: string) => [...document.querySelectorAll<HTMLElement>(".settings-row")].find((item) => item.querySelector(".settings-row__title")?.textContent === title);
const effortShown = () => row("思考深度")?.querySelector(".select-control button")?.textContent?.trim() ?? "";
const alertText = () => document.querySelector(".translation-settings__error")?.textContent ?? "";
const button = (label: string) => [...document.querySelectorAll<HTMLButtonElement>(".editor-panel button")].find((item) => item.textContent?.trim() === label);
const stored = () => JSON.parse(localStorage.getItem("fuyu-translation-settings") ?? "{}") as { reasoningEfforts?: Record<string, string>; reasoningEffort?: unknown };

async function typeModel(value: string) {
  const input = row("模型")?.querySelector<HTMLInputElement>("input");
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setValue.call(input, value);
    input!.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function pickEffort(label: string) {
  await act(async () => { row("思考深度")!.querySelector<HTMLButtonElement>(".select-control button")!.click(); });
  const option = [...document.querySelectorAll<HTMLElement>("[role='option']")].find((item) => item.textContent?.trim() === label);
  await act(async () => { option!.click(); });
}

async function testConnection() {
  const before = translateCalls.length;
  await act(async () => { button("测试连接")!.click(); });
  await until(() => translateCalls.length > before && !button("测试中…"));
  return translateCalls[translateCalls.length - 1];
}

export async function checkReasoningEffort(check: Check) {
  check(effortShown() === "默认（不发送）" && row("思考深度")?.dataset.searchHint?.includes("不认识这个参数的接口会报错"), "Reasoning effort starts at Default and says that services that don't know it return an error");
  await pickEffort("关闭");
  check(stored().reasoningEfforts?.["deepseek:"] === "none" && stored().reasoningEffort === undefined, "Picking Off saves it for this service and model only, not as one global value");
  const sent = await testConnection();
  check(sent.reasoningEffort === "none" && (await until(() => alertText().includes("调回「默认（不发送）」"))), "A failed test that sent the parameter suggests setting it back to Default");

  await typeModel("broken");
  check(effortShown() === "默认（不发送）", "Another model of the same service has its own value, Default until picked");
  const plain = await testConnection();
  check(plain.reasoningEffort === null && (await until(() => alertText().includes("unknown parameter"))) && !alertText().includes("调回"), "A failed test that sent no parameter shows only the error");

  await typeModel("");
  check(effortShown() === "关闭", "Going back to the first model shows its own value again");
  await pickEffort("默认（不发送）");
  check(JSON.stringify(stored().reasoningEfforts) === "{}", "Back to Default removes the saved value");
  localStorage.removeItem("fuyu-translation-settings");
}
