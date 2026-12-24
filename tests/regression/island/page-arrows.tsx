import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { IslandPageArrows } from "../../../src/desktop/ui/windows/island/IslandPageArrows";
import { usePageArrowKeys } from "../../../src/desktop/ui/windows/island/usePageArrowKeys";
import { usePageSwipe } from "../../../src/desktop/ui/windows/island/usePageSwipe";
import { useIslandKeyboard } from "../../../src/desktop/ui/windows/island/useIslandKeyboard";
import { headerPageOrder, type IslandFeatures } from "../../../src/desktop/ui/windows/island/features";
import type { PanelWheelSwitchModifiers } from "../../../src/desktop/ui/lib/settings/types";
import type { IslandMode, IslandPage } from "../../../src/desktop/ui/windows/island/types";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
}, { shouldMockEvents: true });

const automated = new URLSearchParams(location.search).has("test");
const ALL = { todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true, translation: true, calendar: true, screenshots: true } as unknown as IslandFeatures;
const ONLY_TODO = { todo: true } as unknown as IslandFeatures;
const counts = { collapse: 0 };
let jumpTo: ((page: IslandPage) => void) | null = null;

function Fixture({
  features,
  side,
  wheelSwitchPage = false,
  panelWheelSwitchModifiers = "off",
}: {
  features: IslandFeatures;
  side: boolean;
  wheelSwitchPage?: boolean;
  panelWheelSwitchModifiers?: PanelWheelSwitchModifiers;
}) {
  const [page, setPage] = useState<IslandPage>("todo");
  jumpTo = setPage;
  const [mode, setMode] = useState<IslandMode>("expanded");
  const collapse = () => {
    counts.collapse += 1;
    setMode("collapsed");
  };
  useIslandKeyboard(collapse, () => {}, mode, features, page, setPage, "Alt", "Ctrl+Tab", "Ctrl+Shift+Tab");
  usePageArrowKeys({ enabled: true, mode, blocked: false, features, page, homePage: "todo", onPageChange: setPage, onOpenPage: (next) => { setPage(next); setMode("expanded"); }, onCollapse: collapse });
  usePageSwipe({
    enabled: mode === "expanded",
    panelWheelEnabled: mode === "expanded",
    panelWheelModifiers: panelWheelSwitchModifiers,
    headerWheelEnabled: wheelSwitchPage,
    hasTranslator: features.translation,
    features,
    page,
    onPageChange: setPage,
  });
  const style = {
    "--collapsed-island-width": "340px", "--island-scale": 1, "--island-collapsed-scale": 1, "--island-expanded-scale": 1,
    "--expanded-island-width": "560px", "--expanded-island-height": "306px", "--island-background-color": "#2f2f37", "--island-fill": "#2f2f37",
  } as CSSProperties;
  return <main className="stage" style={style}>
    <IslandShell
      mode={mode} page={page} isTucked={false} isDetached={false} showTitle={false} side={side ? "left" : null}
      showCollapsedText appearanceMode="classic" nativeGlassState="disabled" features={features}
      onOpenPage={setPage} onPageChange={setPage} onWindowDragStart={() => {}} onCollapse={collapse}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}}
      pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0} wheelSwitchPage={wheelSwitchPage}
      pageArrows={side ? null : <IslandPageArrows features={features} page={page} onPageChange={setPage} />}
      pageSwitch={{ effect: "wipe", speed: "normal", directional: true }}
    >
      <div className="page-arrows-fixture">
        <input id="fixture-input" aria-label="input" />
        <p id="fixture-page">{page}</p>
        <div id="fixture-strip" style={{ overflowX: "auto", width: 200 }}><div style={{ width: 600, height: 20 }} /></div>
      </div>
    </IslandShell>
  </main>;
}

const fixture = document.getElementById("fixture")!;
const results = document.getElementById("results")!;
const root = createRoot(fixture);
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 60));
const render = (
  features: IslandFeatures,
  side = false,
  wheelSwitchPage = false,
  panelWheelSwitchModifiers: PanelWheelSwitchModifiers = "off",
) => act(async () => {
  root.render(
    <StrictMode>
      <I18nProvider>
        <Fixture
          key={`${side}-${features === ALL}-${wheelSwitchPage}-${panelWheelSwitchModifiers}`}
          features={features}
          side={side}
          wheelSwitchPage={wheelSwitchPage}
          panelWheelSwitchModifiers={panelWheelSwitchModifiers}
        />
      </I18nProvider>
    </StrictMode>,
  );
  await settle();
});
const press = (key: string, target: EventTarget = document.body) => act(async () => {
  target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  await settle();
});
const arrow = (side: "previous" | "next") => document.querySelector<HTMLButtonElement>(`.island-page-arrow--${side}`);
const nameIn = (label: string | null | undefined) => label?.split(/[:：]\s*/).pop() ?? "";
const shownPage = () => document.getElementById("fixture-page")?.textContent ?? "";
const activeDot = () => document.querySelector(".dot-button--active")?.getAttribute("aria-label") ?? "";

async function runChecks() {
  try {
    await render(ALL);
    check(arrow("previous") && arrow("next"), "有好几个页面时左右各一个箭头");
    check(getComputedStyle(arrow("next")!).opacity === "0", "鼠标不在面板上时箭头看不见");
    check(arrow("next")!.tabIndex === -1, "箭头不进 Tab 顺序");
    const startDot = activeDot();
    await act(async () => { arrow("next")!.click(); await settle(); });
    check(shownPage() !== "todo", "点右箭头切到下一页");
    const reveal = (element: Element | null) => (element?.getAnimations() ?? []).flatMap((animation) => (animation.effect as KeyframeEffect).getKeyframes())
      .map((frame) => `${String(frame.maskSize ?? frame.webkitMaskSize ?? "")} @ ${String(frame.maskPosition ?? frame.webkitMaskPosition ?? "")}`)
      .filter((frame) => frame !== " @ ");
    const pageReveal = reveal(document.querySelector(".page-arrows-fixture"));
    check(pageReveal[0] === "200% 100% @ 0% 0%" && pageReveal[1] === "200% 100% @ 100% 0%", `翻到下一页时新页从右边拉开（${pageReveal.join(" → ")}）`);
    check(reveal(arrow("next")).length === 0 && reveal(arrow("previous")).length === 0, "翻页动效不遮两边的箭头");
    check(document.querySelector("[data-page-switch-overlay='edge']"), "幕布边上有一道亮线");
    await act(async () => { for (const animation of document.getAnimations()) animation.finish(); await settle(); });
    check(!document.querySelector("[data-page-switch-overlay]"), "播完亮线删掉");
    check(startDot.includes(nameIn(arrow("previous")!.getAttribute("aria-label"))), "切过去后左箭头的名字是刚才那一页");
    await act(async () => { arrow("previous")!.click(); await settle(); });
    check(shownPage() === "todo", "点左箭头回到原来那页");

    await press("ArrowRight");
    const afterKey = shownPage();
    check(afterKey !== "todo", "按 → 翻到下一页");
    await press("ArrowLeft");
    check(shownPage() === "todo", "按 ← 翻回来");

    const input = document.getElementById("fixture-input") as HTMLInputElement;
    input.focus();
    await press("ArrowRight", input);
    check(shownPage() !== "todo", "光标在空输入框里也能翻页");
    await press("ArrowLeft", input);
    input.value = "hello";
    await press("ArrowRight", input);
    check(shownPage() === "todo", "输入框里有字时方向键留给输入框");
    input.value = "";
    input.blur();

    const swipe = (target: Element, dx: number) => act(async () => {
      for (let step = 0; step < 12; step += 1) target.dispatchEvent(new WheelEvent("wheel", { deltaX: dx, deltaY: 0, bubbles: true }));
      await settle();
    });
    const before = shownPage();
    await swipe(document.getElementById("fixture-page")!, 30);
    const swiped = shownPage();
    check(swiped !== before, "触控板往左滑翻到下一页");
    await press("ArrowLeft");
    check(shownPage() === before, "一次滑动只翻一页");
    await new Promise((resolve) => setTimeout(resolve, 400));
    await swipe(document.getElementById("fixture-strip")!, 30);
    check(shownPage() === before, "在能左右滚动的地方滑动不翻页");

    const menu = document.createElement("div");
    menu.setAttribute("role", "menu");
    document.body.append(menu);
    await press("Escape");
    check(counts.collapse === 0, "菜单开着时 Esc 不收起面板");
    menu.remove();
    await press("ArrowUp");
    check(counts.collapse === 1, "按 ↑ 收起面板");
    await press("ArrowDown");
    check(document.querySelector(".island--expanded"), "收起的岛按 ↓ 重新展开");
    await press("Escape");
    check(counts.collapse === 2, "没有菜单时 Esc 照常收起");

    await render(ALL, false, true);
    const order = headerPageOrder(ALL, true);
    const firstPage = order[0];
    const secondPage = order[1];
    const lastPage = order[order.length - 1];
    await act(async () => { jumpTo?.(firstPage); await settle(); });
    check(shownPage() === firstPage, "切到页头第一页准备测试页头滚轮循环（按页头显示顺序）");
    await act(async () => { for (const animation of document.getAnimations()) animation.finish(); await settle(); });
    const header = document.querySelector<HTMLElement>(".island__header")!;
    const wheelHeader = (deltaY: number) => act(async () => {
      header.dispatchEvent(new WheelEvent("wheel", { deltaY, deltaMode: 0, bubbles: true, cancelable: true }));
      await settle();
    });
    await wheelHeader(-100);
    check(shownPage() === lastPage, "页头向上滚轮在第一页首尾回绕到最后一页");
    const backwardWrapReveal = reveal(document.querySelector(".page-arrows-fixture"));
    check(backwardWrapReveal[0] === "200% 100% @ 100% 0%" && backwardWrapReveal[1] === "200% 100% @ 0% 0%", `首尾向上回绕时新页从左边拉开（${backwardWrapReveal.join(" → ")}）`);
    await wheelHeader(100);
    check(shownPage() === firstPage, "反向滚轮立即解锁并从最后一页回绕回第一页");
    const forwardWrapReveal = reveal(document.querySelector(".page-arrows-fixture"));
    check(forwardWrapReveal[0] === "200% 100% @ 0% 0%" && forwardWrapReveal[1] === "200% 100% @ 100% 0%", `首尾向下回绕时新页从右边拉开（${forwardWrapReveal.join(" → ")}）`);
    await new Promise((resolve) => setTimeout(resolve, 200));
    await wheelHeader(100);
    check(shownPage() === secondPage, "离散机械鼠标滚轮 200ms 冷却后可立即连切下一页");
    await act(async () => { for (const animation of document.getAnimations()) animation.finish(); await settle(); });

    await render(ALL, false, false, "Alt");
    await act(async () => { jumpTo?.(firstPage); await settle(); });
    const panelBody = document.getElementById("fixture-page")!;
    await act(async () => {
      panelBody.dispatchEvent(new WheelEvent("wheel", { deltaY: 100, deltaMode: 0, bubbles: true, cancelable: true }));
      await settle();
    });
    check(shownPage() === firstPage, "展开页未按修饰键滚动不切页");
    await act(async () => {
      panelBody.dispatchEvent(new WheelEvent("wheel", { deltaY: 100, deltaMode: 0, altKey: true, bubbles: true, cancelable: true }));
      await settle();
    });
    check(shownPage() === secondPage, "展开页按住 Alt + 滚轮切到下一页");
    await act(async () => {
      panelBody.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, deltaMode: 0, altKey: true, bubbles: true, cancelable: true }));
      await settle();
    });
    check(shownPage() === firstPage, "展开页按住 Alt + 反向滚轮切回上一页");
    await act(async () => { for (const animation of document.getAnimations()) animation.finish(); await settle(); });

    const reordered: IslandFeatures = {
      ...ALL,
      pageLayout: { order: ["music", "qq", "clipboard", "shelf", "translation", "agents", "todo", "calendar", "screenshots"], hidden: [] },
    };
    await render(reordered);
    await act(async () => { jumpTo?.("music"); await settle(); });
    const orderedButtons = [...document.querySelectorAll<HTMLElement>(".island__header-start button")];
    const messageButton = document.querySelector<HTMLElement>(".island__title .island-message-button");
    const translateIndex = orderedButtons.findIndex((btn) => btn.classList.contains("island-translate-button"));
    const agentIndex = orderedButtons.findIndex((btn) => btn.classList.contains("island__agent-button"));
    check(translateIndex >= 0 && agentIndex > translateIndex, "翻译页纳入顶部标签排序后，AI Agent 可排在翻译页后面（D209）");
    const msgRect = messageButton?.getBoundingClientRect();
    const msgBg = messageButton ? getComputedStyle(messageButton).backgroundColor : "";
    check(Boolean(messageButton) && msgBg === "rgba(0, 0, 0, 0)" && Math.abs((msgRect?.width ?? 0) - 34) < 1 && Math.abs((msgRect?.height ?? 0) - 26) < 1,
      `消息页落在 .island__title 内未选中时背景透明且为 34×26 胶囊尺寸（${msgBg}, ${msgRect?.width.toFixed(0)}×${msgRect?.height.toFixed(0)}，D209）`);
    await act(async () => { jumpTo?.("qq"); await settle(); });
    const pill = document.querySelector<HTMLElement>(".island__page-pill");
    const deadline = Date.now() + 1000;
    while (Date.now() < deadline) {
      const rect = pill?.getBoundingClientRect();
      if (pill?.dataset.shown === "true" && Math.abs((rect?.width ?? 0) - 34) < 1 && Math.abs((rect?.height ?? 0) - 26) < 1) break;
      await new Promise((resolve) => setTimeout(resolve, 40));
    }
    const pillRect = pill?.getBoundingClientRect();
    const activeMsgBg = messageButton ? getComputedStyle(messageButton).backgroundColor : "";
    check(pill?.dataset.shown === "true" && Math.abs((pillRect?.width ?? 0) - 34) < 1 && Math.abs((pillRect?.height ?? 0) - 26) < 1 && activeMsgBg === "rgba(0, 0, 0, 0)",
      `选中消息页时使用 34×26 椭圆高亮胶囊且不叠加圆底（${pillRect?.width.toFixed(0)}×${pillRect?.height.toFixed(0)}，D209）`);

    const pageOrder = reordered.pageLayout!.order;
    await render({ ...ALL, pageLayout: { order: pageOrder, hidden: [], icons: { qq: "emoji:🔔", translation: "text:译文" } } });
    const chosenMessage = document.querySelector<HTMLElement>(".island__header .island-message-button")!;
    const chosenTranslate = document.querySelector<HTMLElement>(".island__header .island-translate-button")!;
    check(chosenMessage.querySelector(".page-glyph--emoji")?.textContent === "🔔" && !chosenMessage.querySelector(".lucide-bell"), "消息页签用自己选的图标，不再固定是铃铛（FB-189）");
    check(chosenTranslate.textContent === "译文" && !chosenTranslate.querySelector(".lucide-languages"), "翻译页签用自己选的文字图标（FB-189）");
    check(chosenTranslate.scrollWidth <= chosenTranslate.clientWidth && chosenTranslate.getBoundingClientRect().width > 34, "文字图标的页签按文字加宽，不溢出");
    await render({ ...ALL, pageLayout: { order: pageOrder, hidden: [], icons: { qq: "image:abc123" } } });
    check(document.querySelector(".island__header .island-message-button .lucide-bell"), "选的图片找不到时消息页签退回铃铛");

    await render(ONLY_TODO);
    check(!arrow("previous") && !arrow("next"), "只有一个页面时不显示箭头");
    await render(ALL, true);
    check(!arrow("next"), "侧边岛不显示箭头");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

if (automated) await runChecks();
else {
  await render(ALL);
  results.textContent = "演示：展开的面板两侧的翻页箭头，鼠标移进面板就出现；方向键能翻页、收起。加 ?test=1 运行检查。";
}
