import { act } from "react";
import { configDirCalls } from "../shared/agentConfigDirsMock";

const setInput = async (input: HTMLInputElement, value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
};

export async function checkAgentConfigDirs(check: (condition: unknown, message: string) => void) {
  const root = document.querySelector<HTMLElement>("[data-agent-config-dirs]");
  const rows = () => [...(root?.querySelectorAll<HTMLElement>("[data-config-dir-provider]") ?? [])];
  const rowOf = (provider: string) => root?.querySelector<HTMLElement>(`[data-config-dir-provider='${provider}']`);

  check(
    Boolean(root)
      && rows().map((row) => row.dataset.configDirProvider).join("|") === "claudeCode|codex"
      && rowOf("codex")?.dataset.configDirSource === "env"
      && root?.querySelector("[data-action='toggle-more-config-dirs']")?.getAttribute("aria-expanded") === "false",
    "Custom config folders shows detected and env-configured agents first while folding undetected ones",
  );

  await act(async () => {
    root?.querySelector<HTMLButtonElement>("[data-action='toggle-more-config-dirs']")?.click();
  });
  check(
    rows().length === 4 && Boolean(rowOf("antigravity")),
    "Expanding custom config folders reveals the remaining undetected agents",
  );

  const claudeInput = rowOf("claudeCode")!.querySelector<HTMLInputElement>("input")!;
  await setInput(claudeInput, "relative/path");
  await act(async () => {
    rowOf("claudeCode")!.querySelector<HTMLButtonElement>("[data-action='save-config-dir']")!.click();
  });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  check(
    Boolean(document.querySelector("[data-config-dir-error]")?.textContent?.includes("完整")),
    "Saving a relative config folder shows a localized validation error",
  );

  await setInput(claudeInput, "D:\\work\\claude-alt");
  await act(async () => {
    rowOf("claudeCode")!.querySelector<HTMLButtonElement>("[data-action='save-config-dir']")!.click();
  });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  check(
    configDirCalls.some((call) => call.command === "set_agent_config_dir" && call.provider === "claudeCode" && call.path === "D:\\work\\claude-alt")
      && rowOf("claudeCode")?.dataset.configDirSource === "override"
      && !document.querySelector("[data-config-dir-error]")
      && root?.querySelector("[data-config-dir-summary]")?.textContent?.includes("1"),
    "Saving a valid custom config folder marks that agent as custom and updates the summary",
  );

  await setInput(claudeInput, "D:\\stuck\\claude");
  await act(async () => {
    rowOf("claudeCode")!.querySelector<HTMLButtonElement>("[data-action='save-config-dir']")!.click();
  });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  check(
    Boolean(document.querySelector("[data-config-dir-error]")?.textContent?.includes("D:\\work\\claude-alt"))
      && rowOf("claudeCode")?.querySelector("code")?.textContent === "D:\\stuck\\claude"
      && !rowOf("claudeCode")?.querySelector("[data-action='save-config-dir']"),
    "Changing the folder while the old hooks stay behind names the old folder and shows the new one as saved",
  );

  await act(async () => {
    root?.querySelector<HTMLButtonElement>("[data-action='reset-all-config-dirs']")?.click();
  });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  check(
    configDirCalls.some((call) => call.command === "reset_agent_config_dirs")
      && rowOf("claudeCode")?.dataset.configDirSource === "default"
      && !root?.querySelector("[data-action='reset-all-config-dirs']"),
    "Reset all clears custom overrides and restores default detection",
  );
}
