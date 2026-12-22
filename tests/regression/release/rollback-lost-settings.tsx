import { mockIPC } from "@tauri-apps/api/mocks";
import { act } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider, LOCALE_STORAGE_KEY, TRANSLATIONS, type LocaleCode } from "../../../src/desktop/ui/i18n";

const CURRENT = "0.4.1";
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true, isTauri: true });
mockIPC((command) => {
  switch (command) {
    case "plugin:app|version": return CURRENT;
    case "updater_configured": return false;
    default: return null;
  }
}, { shouldMockEvents: true });

localStorage.clear();
localStorage.setItem("fuyu-screenshot-settings", JSON.stringify({ historyDays: 0, version: 2 }));
localStorage.setItem("fuyu-agent-push", JSON.stringify({ enabled: true, channel: "ccConnect", titleOnly: true }));
localStorage.setItem("fuyu-setting-presets", JSON.stringify(Array.from({ length: 7 }, (_, index) => ({ id: `p${index}`, name: `P${index}` }))));

const { VersionRollbackCard } = await import("../../../src/desktop/ui/features/updater/VersionRollbackCard");
const { checkOnFirstVisit } = await import("../../../src/desktop/ui/features/updater/updaterController");

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};

async function show(locale: LocaleCode, targetVersion: string) {
  localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  const root = createRoot(stage);
  await act(async () => {
    root.render(<I18nProvider><VersionRollbackCard targetVersion={targetVersion} currentVersion={CURRENT} matchingBackup={null} onCancel={() => {}} /></I18nProvider>);
  });
  return () => act(async () => root.unmount());
}
const listed = () => [...stage.querySelectorAll("li")].map((item) => item.textContent);
const tooWide = () => [stage, ...stage.querySelectorAll<HTMLElement>("*")].filter((element) => element.clientWidth > 0 && element.scrollWidth > element.clientWidth + 1);

try {
  await act(async () => { await checkOnFirstVisit(); });
  for (const locale of ["zh-CN", "en"] as const) {
    const text = TRANSLATIONS[locale].settings.project.update.rollback;
    const close = await show(locale, "0.4.0");
    check(listed().join("\n") === [text.lostSetting.screenshotHistory, text.lostSetting.titleOnly, text.lostSetting.presets].join("\n"), `${locale}: going back to 0.4.0 lists the settings in use that change`);
    check(tooWide().length === 0, `${locale}: nothing overflows in a narrow window`);
    await close();
  }
  const close = await show("zh-CN", "0.4.1-beta.1");
  check(stage.querySelector(".version-rollback__title") && listed().length === 0, "A version that knows these settings lists nothing");
  await close();
  await show("zh-CN", "0.4.0");
  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
