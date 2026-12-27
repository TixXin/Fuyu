import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { isSearchIndexLoaded } from "../../../src/desktop/ui/windows/settings/searchEntries";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import "../shared/settingsMocks";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) {
    if (!original.has(key)) localStorage.removeItem(key);
  }
  for (const [key, value] of original) localStorage.setItem(key, value);
});
for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, pageSwitchSettings: "wipe", pageSwitchDirectional: true }));

saveSettingsLayout("classic");
const root = createRoot(document.getElementById("root")!);
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(() => new Promise<void>((resolve) => setTimeout(resolve, ms)));
const waitFor = async (condition: () => unknown, label: string, timeoutMs = 4000) => {
  const deadline = performance.now() + timeoutMs;
  while (!condition()) {
    if (performance.now() > deadline) throw new Error(`等待超时：${label}`);
    await wait(20);
  }
};
const items = () => [...document.querySelectorAll<HTMLButtonElement>(".settings-sidebar__item[data-category]")];
const tabs = () => [...document.querySelectorAll<HTMLButtonElement>(".settings-tabs__tab")];
const click = (button: HTMLButtonElement) => { act(() => { button.click(); }); };
const reveal = () => {
  const panel = document.querySelector<HTMLElement>(".editor-panel")!;
  return panel.getAnimations().flatMap((animation) => (animation.effect as KeyframeEffect).getKeyframes())
    .map((frame) => `${String(frame.maskSize ?? frame.webkitMaskSize ?? "")} @ ${String(frame.maskPosition ?? frame.webkitMaskPosition ?? "")}`)
    .filter((frame) => frame !== " @ ");
};
const hitsPanel = () => {
  const panel = document.querySelector<HTMLElement>(".editor-panel")!;
  const box = panel.getBoundingClientRect();
  return panel.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));
};
const finishAll = async () => {
  await act(async () => {
    for (const animation of document.getAnimations()) if (animation.effect?.getComputedTiming().endTime !== Infinity) animation.finish();
  });
  await waitFor(
    () => !document.querySelector(".settings-sidebar__ghost, .settings-tabs__ghost, [data-page-switch-overlay]"),
    "换页动效收尾清理",
  );
};

try {
  await act(async () => { root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
  await waitFor(() => items().length >= 2, "侧栏项渲染完成");
  const others = items().filter((item) => !item.classList.contains("settings-sidebar__item--active"));
  click(others[0]);
  await finishAll();
  const first = document.querySelector<HTMLButtonElement>(".settings-sidebar__item--active")!;
  const later = items().find((item) => item.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_PRECEDING && item !== first);
  check(later, "侧栏下面还有别的页");
  click(later!);
  check(document.querySelector(".settings-sidebar__ghost"), "点侧栏后高亮块从原来那一项挪过去");
  check(later!.classList.contains("settings-switch-arriving"), "挪的时候新那一项先不画自己的高亮");
  check(reveal()[0] === "100% 200% @ 0% 0%" && reveal()[1] === "100% 200% @ 0% 100%", `往下点的页从下面拉开（${reveal().join(" → ")}）`);
  check(hitsPanel(), "拉开的过程中还没露出来的地方也点得到");
  click(first);
  check(reveal()[0] === "100% 200% @ 0% 100%" && reveal().length === 2, `连着往上点，上一段立刻收尾，新页从上面拉开（${reveal().join(" → ")}）`);
  check(document.querySelectorAll(".settings-sidebar__ghost").length === 1, "连着点只留一个高亮块");
  const extras = [...document.querySelectorAll<HTMLElement>(".settings-sidebar__ghost, [data-page-switch-overlay]")].flatMap((node) => node.getAnimations());
  await finishAll();
  check(!document.querySelector(".settings-sidebar__ghost") && !document.querySelector(".settings-switch-arriving"), "播完高亮块删掉，新那一项画回自己的高亮");
  check(!document.querySelector("[data-page-switch-overlay]"), "播完幕布边上的亮线也删掉");
  check(extras.length === 2 && extras.every((animation) => animation.playState === "idle"), "高亮块和亮线删掉后，它们的动画也取消，不留在页面里");

  const behavior = items().find((item) => item.dataset.category === "islandLayout");
  check(behavior, "侧栏里有岛");
  click(behavior!);
  await finishAll();
  check(tabs().length >= 2, "岛这一项有几个标签");
  click(tabs()[1]);
  check(document.querySelector(".settings-tabs__ghost"), "点标签后下划线挪过去");
  check(reveal()[0] === "200% 100% @ 0% 0%" && reveal()[1] === "200% 100% @ 100% 0%", `往右的标签从右边拉开（${reveal().join(" → ")}）`);
  await finishAll();
  click(tabs()[0]);
  await finishAll();

  click(tabs().find((tab) => tab.dataset.tab === "behavior")!);
  await finishAll();
  click(document.querySelector<HTMLButtonElement>(".settings-subtabs__tab[data-subtab='behaviorMotion']")!);
  await finishAll();
  await waitFor(() => [...document.querySelectorAll(".editor-panel .settings-choice__option")].some((option) => option.textContent === "直接跳"), "动画页内容加载完", 8000);
  const jump = [...document.querySelectorAll<HTMLButtonElement>(".editor-panel .settings-choice__option")].find((button) => button.textContent === "直接跳");
  check(jump, "动画页里有「标签和侧栏的高亮」");
  click(jump!);
  click(tabs()[1]);
  check(!document.querySelector(".settings-tabs__ghost"), "选「直接跳」后下划线不再挪");
  await finishAll();

  const input = document.querySelector<HTMLInputElement>(".settings-sidebar__search input")!;
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    input.focus();
    setter.call(input, "开机");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await waitFor(() => isSearchIndexLoaded() && document.querySelector(".settings-sidebar__hit[data-page]:not([data-page='behavior'])"), "搜索索引加载并出现结果");
  const hit = document.querySelector<HTMLButtonElement>(".settings-sidebar__hit[data-page]:not([data-page='behavior'])");
  check(hit, "搜「开机」有结果");
  click(hit!);
  check(reveal().length === 0, "从搜索结果跳过去不播换页动效");
  await waitFor(() => document.querySelector(".settings-row--found"), "跳过去高亮找到的那一行");
  check(document.querySelector(".settings-row--found"), "跳过去照样高亮找到的那一行");
  await waitFor(() => !document.querySelector(".settings-row--found"), "找到高亮自动回落", 8000);

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
