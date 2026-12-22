import { act } from "react";
import { withBuiltinTheme } from "../../../src/desktop/ui/lib/theme/builtinThemes";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { settingsCategoryFor, type SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { until } from "../shared/pollUntil";

type Helpers = {
  mount: () => void;
  unfoldSidebar: () => Promise<void>;
  openPage: (category: SettingsCategory) => Promise<void>;
  settingRow: (title: string) => HTMLElement | undefined;
  check: (condition: unknown, message: string) => void;
  restore: () => void;
  messages: string[];
};

export async function runOnyxSettingsRegression(query: URLSearchParams, h: Helpers) {
  try {
    const initial = withBuiltinTheme(DEFAULT_SETTINGS, "onyx");
    localStorage.setItem("fuyu-settings", JSON.stringify(initial));
    await import("../../../src/desktop/ui/windows/settings/ThemeSettingsPage");
    await act(async () => { h.mount(); });
    await h.unfoldSidebar();
    const target = settingsCategoryFor(query.get("page") ?? "themeStyle") ?? "themeStyle";
    await h.openPage("themeStyle");
    await until(() => Boolean(h.settingRow("界面风格")), 4000);
    h.check(document.documentElement.dataset.skin === "onyx", "Onyx settings window mounts data-skin=onyx on html");

    const skinRow = h.settingRow("界面风格");
    const skinButton = (label: string) => [...(skinRow?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((btn) => btn.textContent === label);
    h.check(skinButton("曜石")?.getAttribute("aria-pressed") === "true", "Interface style row starts on Onyx");
    await act(async () => { skinButton("标准")?.click(); });
    h.check(!document.documentElement.hasAttribute("data-skin"), "Switching interface style to Standard removes data-skin");
    await act(async () => { skinButton("曜石")?.click(); });
    h.check(document.documentElement.dataset.skin === "onyx", "Switching back to Onyx restores data-skin=onyx");

    const stage = document.querySelector<HTMLElement>(".settings-stage")!;
    await until(() => getComputedStyle(stage).backgroundColor === "rgb(30, 30, 32)", 2000);
    h.check(getComputedStyle(stage).backgroundColor === "rgb(30, 30, 32)", `Settings stage uses Onyx grey background (${getComputedStyle(stage).backgroundColor})`);
    const panel = document.querySelector<HTMLElement>(".editor-panel")!;
    h.check(panel.scrollWidth <= panel.clientWidth, "Onyx appearance style page has no horizontal overflow");

    if (target !== "themeStyle") await h.openPage(target);
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    document.documentElement.dataset.testResult = "failed";
    h.messages.push(`FAIL ${String(error)}`);
    console.error(error);
  } finally {
    h.restore();
    document.getElementById("results")!.textContent = h.messages.join("\n");
  }
}
