import { act } from "react";
import { until } from "../shared/pollUntil";
import { listProviderModelsCalls } from "../shared/settingsMocks";

type Check = (condition: unknown, message: string) => void;

const row = (title: string) =>
  [...document.querySelectorAll<HTMLElement>(".settings-row")].find((item) => item.querySelector(".settings-row__title")?.textContent === title);
const button = (label: string) =>
  [...document.querySelectorAll<HTMLButtonElement>(".editor-panel button")].find((item) => item.textContent?.trim() === label);
const stored = () => JSON.parse(localStorage.getItem("fuyu-translation-settings") ?? "{}") as { provider?: string; customBaseUrl?: string; models?: Record<string, string> };

async function typeInto(input: HTMLInputElement | null | undefined, value: string) {
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setValue.call(input, value);
    input!.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function pickSelect(container: HTMLElement | undefined, optionLabel: string) {
  await act(async () => {
    container!.querySelector<HTMLButtonElement>(".select-control button")!.click();
  });
  const option = [...document.querySelectorAll<HTMLElement>("[role='option']")].find((item) => item.textContent?.trim() === optionLabel);
  await act(async () => {
    option!.click();
  });
}

export async function checkProviderModelFetch(check: Check) {
  await pickSelect(row("服务商"), "自定义（OpenAI 兼容）");
  await until(() => Boolean(row("接口地址")));

  await typeInto(row("接口地址")?.querySelector<HTMLInputElement>("input"), "https://relay.example.com/v1");
  await typeInto(row("API 密钥")?.querySelector<HTMLInputElement>("input"), "sk-relay-demo");

  const before = listProviderModelsCalls.length;
  await act(async () => {
    button("拉取模型")!.click();
  });
  await until(() => listProviderModelsCalls.length > before && !button("拉取中…"));
  const sent = listProviderModelsCalls[listProviderModelsCalls.length - 1];
  check(
    sent.provider === "custom"
      && sent.baseUrl === "https://relay.example.com/v1"
      && row("模型")?.textContent?.includes("已拉取 2 个模型"),
    "Fetching models saves draft secret and queries /models for the custom base URL",
  );

  await pickSelect(row("模型"), "gpt-4.1-mini");
  check(
    row("模型")?.querySelector<HTMLInputElement>("input")?.value === "gpt-4.1-mini"
      && stored().models?.custom === "gpt-4.1-mini",
    "Picking a fetched model fills the model input and persists it",
  );

  await typeInto(row("接口地址")?.querySelector<HTMLInputElement>("input"), "https://broken.example.com/v1");
  check(!row("模型")?.querySelector(".select-control"), "Changing custom base URL clears stale fetched model options");

  const beforeErr = listProviderModelsCalls.length;
  await act(async () => {
    button("拉取模型")!.click();
  });
  await until(() => listProviderModelsCalls.length > beforeErr && Boolean(row("模型")?.querySelector(".translation-settings__error")));
  check(
    row("模型")?.querySelector(".translation-settings__error")?.textContent?.includes("invalid api key")
      && Boolean(row("模型")?.querySelector<HTMLInputElement>("input")),
    "A failed fetch reports the error inline while keeping manual model entry available",
  );

  localStorage.removeItem("fuyu-translation-settings");
}
