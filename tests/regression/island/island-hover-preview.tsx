import { act, Component, StrictMode, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import { switchOff } from "../plugin/builtinsOffMocks";
import { until } from "../shared/pollUntil";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import { ISLAND_HOVER_CHANGED_EVENT } from "../../../src/desktop/ui/windows/island/api";
import { I18nProvider, LOCALE_STORAGE_KEY, preloadI18n, type LocaleCode } from "../../../src/desktop/ui/i18n";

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

async function interactiveCheck() {
  crash = null;
  localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
  const today = new Date();
  const dateStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;
  localStorage.setItem("fuyu-current-date", dateStr);
  localStorage.setItem("fuyu-todos", JSON.stringify([{ id: "hp-1", title: "提交周报", completed: false, createdAt: 1 }]));
  localStorage.setItem("fuyu-timers", JSON.stringify([{ id: "hp-t1", kind: "countdown", durationMs: 600_000, elapsedMs: 0, runningSince: Date.now(), alerted: false }]));
  localStorage.setItem("fuyu-settings", JSON.stringify({
    expandTrigger: "preview",
    hoverExpandDelayMs: 60,
    previewSources: ["timer", "todo"],
    previewLayout: "single",
    previewRotate: false,
  }));
  await mount();
  check(await until(() => document.querySelector("#root .island--collapsed"), 3000), "interactive: island starts collapsed");
  await hover(true);
  check(await until(() => Boolean(openPreview()?.querySelector(".island-hover-preview__card")), 3000), "interactive: hovering opens preview cards for active sources");

  const dots = [...document.querySelectorAll<HTMLButtonElement>("#root .island-hover-preview__dot")];
  check(dots.length >= 2, `interactive: multiple active sources expose switch dots (${dots.length})`);
  const firstTitle = openPreview()?.querySelector(".island-hover-preview__title")?.textContent ?? "";
  await act(async () => { dots[1].click(); });
  check(
    dots[1].getAttribute("aria-selected") === "true"
      && (openPreview()?.querySelector(".island-hover-preview__title")?.textContent ?? "") !== firstTitle,
    "interactive: clicking a preview dot switches the displayed card",
  );

  await act(async () => {
    openPreview()?.dispatchEvent(new WheelEvent("wheel", { deltaY: -40, bubbles: true, cancelable: true }));
  });
  check(await until(() => !openPreview() && Boolean(document.querySelector("#root .island--collapsed")), 2000), "interactive: scrolling up on preview closes it back to collapsed");

  await hover(false);
  await hover(true);
  check(await until(() => Boolean(openPreview()?.querySelector(".island-hover-preview__card")), 3000), "interactive: hovering again reopens preview card");
  await act(async () => {
    openPreview()?.querySelector<HTMLElement>(".island-hover-preview__card")?.click();
  });
  check(await until(() => Boolean(document.querySelector("#root .island--expanded")) && !openPreview(), 3000), "interactive: clicking preview card expands the island and closes preview");

  await act(async () => {
    document.querySelector<HTMLElement>("#root .island__collapse-target")?.click();
  });
  check(await until(() => Boolean(document.querySelector("#root .island--collapsed")), 2000), "interactive: clicking collapse returns to collapsed island");

  await hover(false);
  await hover(true);
  check(await until(() => Boolean(openPreview()), 3000), "interactive: preview reopens before wheel expand");
  await act(async () => {
    openPreview()?.dispatchEvent(new WheelEvent("wheel", { deltaY: 40, bubbles: true, cancelable: true }));
  });
  check(await until(() => Boolean(document.querySelector("#root .island--expanded")) && !openPreview(), 3000), "interactive: scrolling down on preview expands the island");

  await unmount();
  localStorage.removeItem("fuyu-todos");
  localStorage.removeItem("fuyu-timers");
  localStorage.removeItem("fuyu-current-date");
}

try {
  await switchOff([]);
  await hoverCheck("zh-CN", "悬停预览");
  await hoverCheck("en", "Hover preview");
  await emptyHideCheck();
  await interactiveCheck();
  results.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
} finally {
  await unmount();
}
