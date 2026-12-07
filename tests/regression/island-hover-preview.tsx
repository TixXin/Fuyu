import { act, Component, StrictMode, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../src/styles/tokens.css";
import { switchOff } from "./builtinsOffMocks";
import { until } from "./pollUntil";
import { IslandApp } from "../../src/windows/island/IslandApp";
import { ISLAND_HOVER_CHANGED_EVENT } from "../../src/windows/island/api";
import { I18nProvider, LOCALE_STORAGE_KEY, preloadI18n, type LocaleCode } from "../../src/i18n";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) if (!original.has(key)) localStorage.removeItem(key);
  for (const [key, value] of original) localStorage.setItem(key, value);
});
for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem("fuyu-qq-notification-access-requested", "true");
localStorage.setItem("fuyu-settings", JSON.stringify({ expandTrigger: "preview", hoverExpandDelayMs: 100 }));

let crash: Error | null = null;
class Boundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(error: Error) {
    crash = error;
  }
  render() {
    return this.state.failed ? <div className="lab-crashed" /> : this.props.children;
  }
}

let root: Root | null = null;
const mount = () => act(async () => {
  root = createRoot(document.getElementById("root")!);
  root.render(<StrictMode><Boundary><I18nProvider><IslandApp /></I18nProvider></Boundary></StrictMode>);
});
const unmount = () => act(async () => {
  root?.unmount();
  root = null;
});
const hover = (inside: boolean) => act(async () => { await emit(ISLAND_HOVER_CHANGED_EVENT, inside); });
const openPreview = () => document.querySelector<HTMLElement>("#root .island--preview .island-hover-preview");

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};

async function hoverCheck(locale: LocaleCode, label: string) {
  crash = null;
  localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  const dictionary = await preloadI18n(locale, null);
  check(dictionary.settings.expand === undefined, `${locale}: the island window loads only the core copy, without the settings expand section`);
  await mount();
  check(await until(() => document.querySelector("#root .island--collapsed"), 3000), `${locale}: the island starts collapsed`);
  await hover(true);
  await until(() => openPreview() || crash, 3000);
  check(!crash, `${locale}: hovering the island does not crash it${crash ? ` (${(crash as Error).message})` : ""}`);
  check(openPreview() && openPreview()!.querySelector(".island-hover-preview__title")?.textContent, `${locale}: hovering the island opens the preview card`);
  check(openPreview()!.getAttribute("aria-label") === label, `${locale}: the preview card is labelled "${label}"`);
  await hover(false);
  check(await until(() => !openPreview(), 2000), `${locale}: leaving the island closes the preview card`);
  await unmount();
}

async function emptyHideCheck() {
  crash = null;
  localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
  localStorage.setItem("fuyu-settings", JSON.stringify({
    expandTrigger: "preview",
    hoverExpandDelayMs: 60,
    previewSources: ["agent"],
    previewEmptyAction: "hide",
  }));
  await mount();
  check(await until(() => document.querySelector("#root .island--collapsed"), 3000), "empty hide: island starts collapsed");
  await hover(true);
  await new Promise((resolve) => setTimeout(resolve, 250));
  check(!openPreview(), "empty hide: stays closed when no configured source is active");
  await hover(false);
  await unmount();
}

try {
  await switchOff([]);
  await hoverCheck("zh-CN", "悬停预览");
  await hoverCheck("en", "Hover preview");
  await emptyHideCheck();
  results.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
} finally {
  await unmount();
}
