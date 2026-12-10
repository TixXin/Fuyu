import { act } from "react";
import { until } from "../shared/pollUntil";
import { STORAGE_KEY } from "../../../src/desktop/ui/lib/ai-services/storage";

type Check = (condition: unknown, message: string) => void;

const combo = (label: string) =>
  document.querySelector<HTMLButtonElement>(`.editor-panel button[role="combobox"][aria-label="${label}"]`);

const inputByLabel = (label: string) =>
  document.querySelector<HTMLInputElement>(`.editor-panel input[aria-label="${label}"]`);

const openOptions = async (label: string) => {
  const trigger = combo(label);
  if (!trigger) throw new Error(`Missing combobox ${label}`);
  await act(async () => { trigger.click(); });
  const list = [...document.querySelectorAll<HTMLElement>('[role="option"]')].map((item) => item.dataset.value ?? "");
  await act(async () => { trigger.click(); });
  return list;
};

const waitForOption = async (label: string, value: string) => {
  const trigger = combo(label);
  if (!trigger) throw new Error(`Missing combobox ${label}`);
  await act(async () => { trigger.click(); });
  const found = await until(() => Boolean(document.querySelector(`[role="option"][data-value="${value}"]`)));
  await act(async () => { trigger.click(); });
  return found;
};

const pickOption = async (label: string, value: string) => {
  const trigger = combo(label);
  if (!trigger) throw new Error(`Missing combobox ${label}`);
  await act(async () => { trigger.click(); });
  const option = document.querySelector<HTMLElement>(`[role="option"][data-value="${value}"]`);
  if (!option) throw new Error(`Missing option ${value} in ${label}`);
  await act(async () => { option.click(); });
};

const changeInput = async (input: HTMLInputElement, value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
};

export async function checkAiPurposeOverrides(check: Check, openAiServices: () => Promise<void>) {
  const previous = localStorage.getItem(STORAGE_KEY);
  try {
    localStorage.removeItem(STORAGE_KEY);
    await openAiServices();
    await until(() => Boolean(combo("翻译") && combo("问答与改写") && combo("看图")));

    check(
      combo("翻译")?.textContent?.trim() === "跟随默认"
        && combo("问答与改写")?.textContent?.trim() === "跟随默认"
        && combo("看图")?.textContent?.trim() === "跟随默认",
      "AI services purpose overrides all start on Follow default",
    );

    await waitForOption("翻译", "deepseek");
    const initialTranslate = await openOptions("翻译");
    check(
      initialTranslate.includes("deepseek") && !initialTranslate.includes("openai"),
      "Purpose provider dropdown lists only providers with a saved key",
    );
    const initialVision = await openOptions("看图");
    check(
      initialVision.length === 1 && initialVision[0] === "",
      "Vision override lists only Follow default until a configured model is marked as vision-capable",
    );

    await pickOption("服务商", "openai");
    await changeInput(inputByLabel("模型")!, "gpt-4o");
    const visionToggle = [...document.querySelectorAll<HTMLElement>(".settings-row")]
      .find((row) => row.querySelector(".settings-row__title")?.textContent === "这个模型能看图")
      ?.querySelector<HTMLInputElement>("input[type='checkbox']");
    await act(async () => { visionToggle?.click(); });
    await changeInput(inputByLabel("API 密钥")!, "sk-test-openai");
    const saveButton = [...document.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent === "保存密钥");
    await act(async () => { saveButton?.click(); });

    check(
      await waitForOption("翻译", "openai") && await waitForOption("看图", "openai:gpt-4o"),
      "Saving OpenAI key and marking gpt-4o for images adds OpenAI to purpose pickers and gpt-4o to vision picker",
    );
    const visionAfter = await openOptions("看图");
    check(
      !visionAfter.some((value) => value.startsWith("deepseek:")),
      "Vision override excludes non-vision models such as DeepSeek",
    );

    await pickOption("翻译", "deepseek");
    check(await until(() => Boolean(inputByLabel("翻译 指定模型"))), "Selecting a translation override reveals its model input");
    await changeInput(inputByLabel("翻译 指定模型")!, "deepseek-chat");
    await pickOption("问答与改写", "openai");
    await pickOption("看图", "openai:gpt-4o");

    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as { overrides?: Record<string, { provider: string; model: string }> };
    check(
      saved.overrides?.translate?.provider === "deepseek"
        && saved.overrides?.translate?.model === "deepseek-chat"
        && saved.overrides?.ask?.provider === "openai"
        && saved.overrides?.vision?.provider === "openai"
        && saved.overrides?.vision?.model === "gpt-4o",
      "Purpose overrides persist into fuyu-translation-settings",
    );

    await pickOption("翻译", "");
    await pickOption("问答与改写", "");
    await pickOption("看图", "");
    check(!inputByLabel("翻译 指定模型") && !inputByLabel("问答与改写 指定模型"), "Resetting purpose overrides to Follow default hides model inputs");

    const cleared = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as { overrides?: Record<string, unknown> };
    check(Object.keys(cleared.overrides ?? {}).length === 0, "Clearing purpose overrides empties overrides in storage");

    const deleteButton = [...document.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent === "删除已保存密钥");
    await act(async () => { deleteButton?.click(); });

    await pickOption("服务商", "custom");
    await changeInput(inputByLabel("接口地址")!, "http://127.0.0.1:11434/v1");
    const testBtnLocal = () =>
      [...document.querySelectorAll<HTMLButtonElement>(".editor-panel button")].find((button) => button.textContent === "测试连接");
    check(await until(() => Boolean(testBtnLocal())), "Loopback custom URL shows Test connection button even without an API key");
    await changeInput(inputByLabel("接口地址")!, "https://relay.example.com/v1");
    check(await until(() => !testBtnLocal()), "Remote custom URL without a saved or typed API key hides Test connection button");
    await changeInput(inputByLabel("模型")!, "gpt-4.1-mini");
    await changeInput(inputByLabel("配置名称（留空自动命名）")!, "中转主线路");
    const saveProfileBtn = [...document.querySelectorAll<HTMLButtonElement>(".ai-profiles__save button")]
      .find((button) => button.textContent === "保存当前");
    await act(async () => { saveProfileBtn?.click(); });
    check(
      await until(() => document.querySelectorAll(".ai-profiles__item").length === 1)
        && document.querySelector(".ai-profiles__name")?.textContent === "中转主线路",
      "Custom endpoint profile saves with its URL and model",
    );

    const copyBtn = [...document.querySelectorAll<HTMLButtonElement>(".ai-profiles__item button")]
      .find((button) => button.textContent === "复制");
    await act(async () => { copyBtn?.click(); });
    check(
      await until(() => document.querySelectorAll(".ai-profiles__item").length === 2)
        && [...document.querySelectorAll(".ai-profiles__name")].map((node) => node.textContent).join("|") === "中转主线路|中转主线路 (副本)",
      "One-click duplicate clones the custom endpoint profile with a copy name and activates it",
    );
    await changeInput(inputByLabel("模型")!, "claude-sonnet-4");
    check(
      [...document.querySelectorAll(".ai-profiles__summary")][1]?.textContent?.includes("claude-sonnet-4"),
      "Editing the model updates the active duplicated custom profile without altering the original",
    );

    const profileItems = [...document.querySelectorAll<HTMLElement>(".ai-profiles__item")];
    const copySwitch = profileItems[1].querySelector<HTMLInputElement>("input[type='checkbox']");
    await act(async () => { copySwitch?.click(); });
    const copyUseBtn = [...profileItems[1].querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent === "使用");
    check(
      copyUseBtn?.disabled === true && inputByLabel("模型")?.value === "gpt-4.1-mini",
      "Disabling the active custom profile falls back to the remaining enabled profile and disables Use",
    );

    const moonshotToggle = document.querySelector<HTMLInputElement>('[data-provider-toggle="moonshot"] input[type="checkbox"]');
    await act(async () => { moonshotToggle?.click(); });
    const providerChoicesAfterOff = await openOptions("服务商");
    check(!providerChoicesAfterOff.includes("moonshot"), "Quick-disabling a provider removes it from the provider dropdown");

    const customToggle = document.querySelector<HTMLInputElement>('[data-provider-toggle="custom"] input[type="checkbox"]');
    await act(async () => { customToggle?.click(); });
    check(
      await until(() => combo("服务商")?.textContent?.trim() !== "自定义（OpenAI 兼容）"),
      "Quick-disabling the currently selected provider switches to the next enabled provider automatically",
    );

    await act(async () => {
      document.querySelector<HTMLInputElement>('[data-provider-toggle="moonshot"] input[type="checkbox"]')?.click();
    });
    await act(async () => {
      document.querySelector<HTMLInputElement>('[data-provider-toggle="custom"] input[type="checkbox"]')?.click();
    });
    for (let index = 0; index < 2; index += 1) {
      const removeBtn = [...document.querySelectorAll<HTMLButtonElement>(".ai-profiles__actions button")]
        .find((node) => node.textContent === "删除");
      if (!removeBtn) break;
      await act(async () => { removeBtn.click(); });
    }
    check(document.querySelectorAll(".ai-profiles__item").length === 0, "Deleting saved custom profiles clears the list cleanly");
  } finally {
    if (previous === null) localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, previous);
  }
}
