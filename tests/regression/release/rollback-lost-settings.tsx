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
localStorage.setItem("fuyu-settings", JSON.stringify({ notFullscreenApps: [{ process: "tool.exe", name: "Tool" }] }));
localStorage.setItem("fuyu-translation-settings", JSON.stringify({ provider: "ecdict" }));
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

const OLD_BACKUP = { id: "pre-update-0.4.0-20261201-100000", fromVersion: "0.4.0", toVersion: "0.4.1", createdAt: 0, size: 1, files: 1, skipped: [] };

async function show(locale: LocaleCode, targetVersion: string, matchingBackup: typeof OLD_BACKUP | null = null) {
  localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  const root = createRoot(stage);
  await act(async () => {
    root.render(<I18nProvider><VersionRollbackCard targetVersion={targetVersion} currentVersion={CURRENT} matchingBackup={matchingBackup} onCancel={() => {}} /></I18nProvider>);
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
    check(listed().join("\n") === [text.lostSetting.screenshotHistory, text.lostSetting.titleOnly, text.lostSetting.presets, text.lostSetting.notFullscreen, text.lostSetting.pluginEngine].join("\n"), `${locale}: going back to 0.4.0 lists the settings in use that change`);
    check(stage.querySelector(".version-rollback__lost")?.textContent?.endsWith(text.lostSettingsComeBack), `${locale}: it says that they come back after updating again`);
    check(tooWide().length === 0, `${locale}: nothing overflows in a narrow window`);
    await close();
  }
  const comesBack = TRANSLATIONS["zh-CN"].settings.project.update.rollback.lostSettingsComeBack;
  const closeRestoring = await show("zh-CN", "0.4.0", OLD_BACKUP);
  check(!stage.textContent?.includes(comesBack), "Nothing is promised while the old backup is to be restored");
  await act(async () => stage.querySelector<HTMLInputElement>("input[type='checkbox']")!.click());
  check(stage.textContent?.includes(comesBack), "The promise shows again once the backup is unticked");
  await closeRestoring();
  const { notFullscreen, pluginEngine } = TRANSLATIONS["zh-CN"].settings.project.update.rollback.lostSetting;
  const gone = TRANSLATIONS["zh-CN"].settings.project.update.rollback.notFullscreenGone;
  const closeFirstBeta = await show("zh-CN", "0.4.1-beta.1");
  check(listed().join() === [notFullscreen, pluginEngine].join() && stage.textContent?.includes(comesBack), "The first beta of 0.4.1 lists only the settings it does not know, and they come back");
  await closeFirstBeta();
  const closeBeta = await show("zh-CN", "0.4.1-beta.2");
  check(listed().join() === gone && gone.includes("会丢失"), "The second beta knows plugin engines, so only the list is named, and it says the list will be lost");
  check(!stage.textContent?.includes(comesBack), "It drops the copy of what it does not know, so nothing is promised");
  await closeBeta();
  const closeEnglish = await show("en", "0.4.1-beta.2");
  check(listed().join().includes("will be lost") && tooWide().length === 0, "English says so too, and it fits");
  await closeEnglish();
  const closeVeryOld = await show("zh-CN", "0.3.17");
  check(listed().includes(gone), "A version that does not keep the copy loses the list as well");
  await closeVeryOld();
  const close = await show("zh-CN", "0.4.1-beta.3");
  check(stage.querySelector(".version-rollback__title") && listed().length === 0, "A version that knows these settings lists nothing");
  await close();
  localStorage.setItem("fuyu-settings", JSON.stringify({ gameModeApps: [{ process: "slides.exe", name: "Slides", action: "both", onlyWhenFilled: true }] }));
  const closeTuck = await show("zh-CN", "0.4.1-beta.3");
  check(listed().join() === TRANSLATIONS["zh-CN"].settings.project.update.rollback.lostSetting.tuckChoices, "An app that waits until it fills the screen is named");
  check(stage.textContent?.includes(comesBack), "Its own copy outlives that version, so it comes back");
  await closeTuck();
  localStorage.setItem("fuyu-settings", JSON.stringify({ notFullscreenApps: [{ process: "tool.exe", name: "Tool" }] }));
  await show("zh-CN", "0.4.0");
  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
