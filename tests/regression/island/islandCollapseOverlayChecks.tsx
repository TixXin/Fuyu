import { act, StrictMode, useState, type CSSProperties, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { SelectControl } from "../../../src/desktop/ui/components/controls/SelectControl";
import { AgentArrangeButton } from "../../../src/desktop/ui/features/agent-status/AgentArrangeButton";
import { agentArrange } from "../../../src/desktop/ui/features/agent-status/plugin/islandState";
import { ClipboardHistoryPanel } from "../../../src/desktop/ui/features/clipboard/ClipboardHistoryPanel";
import { ClipboardTitleBar } from "../../../src/desktop/ui/windows/clipboard/ClipboardTitleBar";
import { MailPanel, useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import { useIslandContributions } from "../../../src/desktop/ui/features/plugin-kernel/useIslandContributions";
import { screenshotIsland } from "../../../src/desktop/ui/features/screenshot/plugin/islandState";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import type { TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import type { IslandFeatures } from "../../../src/desktop/ui/windows/island/features";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import type { IslandMode, IslandPage } from "../../../src/desktop/ui/windows/island/types";
import { animationsDone, until } from "../shared/pollUntil";

const noop = () => {};
const SCREENSHOT_HINT = [{ kind: "hint" as const, key: "screenshot.start" }];

function MailReaderFixture() {
  const controller = useMail(false);
  return <MailPanel controller={controller} navigation={null} />;
}

const ARRANGE_FIXTURE = { view: "focused" as const, sort: "status" as const, group: "computer" as const, onChange: noop };

function ScreenshotHeaderFixture({ onDelay }: { onDelay: (seconds: number) => void }) {
  screenshotIsland.useProvide({ recording: null, delay: null, notice: null, peek: null, openHistory: null, startDelayed: onDelay });
  useIslandContributions("fuyu.screenshots", "test-header-delay", SCREENSHOT_HINT);
  return <div style={{ padding: 12 }}>screenshot fixture</div>;
}

function ArrangeProviderFixture() {
  agentArrange.useProvide(ARRANGE_FIXTURE);
  return (
    <div style={{ padding: 12, display: "flex", justifyContent: "flex-end", height: 120 }}>
      <AgentArrangeButton view="bento" sort="status" group="computer" cardEffects="sparkle" hideFinished={false} onChange={noop} />
    </div>
  );
}

type CollapseOverlayContext = {
  root: HTMLElement;
  features: IslandFeatures;
  todoProps: TodoPageProps;
  check: (condition: unknown, label: string) => void;
  pressAt: (x: number, y: number) => Promise<Element>;
  centerSpot: (element: Element) => { x: number; y: number };
  getIslandMenuCloseCalls: () => number;
};

export async function runCollapseOverlayChecks({ root, features, todoProps, check, pressAt, centerSpot, getIslandMenuCloseCalls }: CollapseOverlayContext) {
  const reactRoot = createRoot(root);
  const find = <T extends Element = HTMLElement>(selector: string) => root.querySelector<T>(selector);
  const press = (element: Element) => {
    const spot = centerSpot(element);
    return pressAt(spot.x, spot.y);
  };
  let setShellMode: ((mode: IslandMode) => void) | null = null;
  let setShellPage: ((page: IslandPage) => void) | null = null;
  let setShellWidth: ((width: number) => void) | null = null;

  function CollapsibleFrame({ children, shellFeatures = features }: { children: ReactNode; shellFeatures?: IslandFeatures }) {
    const [mode, setMode] = useState<IslandMode>("expanded");
    const [page, setPage] = useState<IslandPage>("todo");
    const [width, setWidth] = useState(560);
    setShellMode = setMode;
    setShellPage = setPage;
    setShellWidth = setWidth;
    return (
      <div className={`stage stage--${mode}`} style={{ "--expanded-island-width": `${width}px` } as CSSProperties}>
        <IslandShell
          mode={mode} page={page} isTucked={false} isDetached={true} showTitle={false}
          showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled" features={shellFeatures}
          onOpenPage={() => setMode("expanded")} onPageChange={setPage} onWindowDragStart={noop} onCollapse={() => setMode("collapsed")}
          onResetPosition={noop} minimizesToTray onMinimize={noop} onOpenSettings={noop} onOpenTranslator={noop} onTuck={noop} onReveal={noop}
          pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}
        >
          {children}
        </IslandShell>
      </div>
    );
  }

  let mountSeq = 0;
  const waitExpanded = (label: string) =>
    until(() => Boolean(find("#island-panel[aria-hidden='false']")) && animationsDone(root), 4000).then((ok) => check(ok, label));
  const mount = async (view: ReactNode, shellFeatures?: IslandFeatures) => {
    mountSeq += 1;
    await act(async () => { reactRoot.render(<StrictMode><CollapsibleFrame key={mountSeq} shellFeatures={shellFeatures}>{view}</CollapsibleFrame></StrictMode>); });
    await waitExpanded("收起联动检查：测试壳展开就绪");
  };
  const collapseByHoverLeave = () => act(async () => { setShellMode?.("collapsed"); });
  const expandAgain = async () => {
    await act(async () => { setShellMode?.("expanded"); });
    await waitExpanded("收起联动检查：再次展开就绪");
  };

  try {
    await mount(<TodoIslandPage {...todoProps} />);
    check(await until(() => Boolean(find(".todo-tag-button") && find(".todo-date-picker > .todo-date-picker__button"))), "收起联动检查：待办页已展开");

    await press(find(".todo-tag-button")!);
    check(await until(() => Boolean(document.querySelector(".row-menu[role='menu']"))), "收起联动检查：待办旗帜下拉菜单打开");

    await collapseByHoverLeave();
    check(find("#island-panel")?.getAttribute("aria-hidden") === "true", "收起联动检查：鼠标移出后岛自动收起");
    check(!document.querySelector(".row-menu[role='menu']"), "收起联动检查：岛自动收起时待办旗帜下拉菜单同步关闭");

    await expandAgain();
    check(!document.querySelector(".row-menu[role='menu']"), "收起联动检查：再次展开岛时旗帜下拉菜单不残留");

    await press(find(".todo-tag-button")!);
    check(await until(() => Boolean(document.querySelector(".row-menu [role='menuitem']"))), "收起联动检查：再次打开旗帜下拉菜单");
    await press(document.querySelector<HTMLButtonElement>(".row-menu [role='menuitem']")!);
    check(await until(() => Boolean(document.querySelector(".todo-date-calendar[role='dialog']"))), "收起联动检查：截止日期弹窗已打开");

    await collapseByHoverLeave();
    check(!document.querySelector(".todo-date-calendar[role='dialog']"), "收起联动检查：岛自动收起时截止日期弹窗同步关闭");

    await expandAgain();
    await press(find(".todo-date-picker > .todo-date-picker__button")!);
    check(await until(() => Boolean(document.querySelector(".todo-date-calendar[role='dialog']"))), "收起联动检查：输入栏日期选择弹窗已打开");

    await collapseByHoverLeave();
    check(!document.querySelector(".todo-date-calendar[role='dialog']"), "收起联动检查：岛自动收起时输入栏日期选择弹窗同步关闭");

    const menuFitsPanel = (menu: HTMLElement, panel: HTMLElement) => {
      const m = menu.getBoundingClientRect();
      const p = panel.getBoundingClientRect();
      const cells = [...menu.querySelectorAll<HTMLElement>(".agent-arrange__title, .agent-arrange__option")];
      return getComputedStyle(menu).visibility !== "hidden"
        && m.width > 0
        && m.left >= p.left - 0.5
        && m.right <= p.right + 0.5
        && m.bottom <= p.bottom + 0.5
        && menu.scrollWidth <= menu.clientWidth + 0.5
        && cells.length >= 12
        && cells.every((cell) => {
          const box = cell.getBoundingClientRect();
          return box.left >= p.left - 0.5 && box.right <= p.right + 0.5;
        });
    };

    const arrangePicked: string[] = [];
    await mount(
      <div style={{ padding: 12, display: "flex", gap: 12 }}>
        <AgentArrangeButton view="split" sort="status" group="none" onChange={(patch) => arrangePicked.push(JSON.stringify(patch))} />
        <SelectControl value="auto" options={[{ value: "auto", label: "自动" }, { value: "en", label: "English" }]} ariaLabel="语言" onChange={noop} />
      </div>,
    );
    check(await until(() => Boolean(find(".agent-arrange button") && find(".select-control__trigger"))), "收起联动检查：排列按钮与下拉控件已渲染");
    await press(find(".agent-arrange button")!);
    check(await until(() => Boolean(find(".agent-arrange__menu[role='dialog']"))), "收起联动检查：Agent 排列弹窗已打开");
    check(
      await until(() => {
        const menu = find(".agent-arrange__menu[role='dialog']");
        const panel = find("#island-panel");
        return Boolean(menu && panel && menuFitsPanel(menu, panel));
      }, 1500),
      "FB-79：靠左的 Agent 排列按钮打开后菜单钳位在岛屿面板内，不超出左边界被裁切",
    );
    const firstOption = find<HTMLButtonElement>(".agent-arrange__menu .agent-arrange__option");
    if (firstOption) await act(async () => { firstOption.click(); });
    check(arrangePicked.length === 1 && find("#island-panel")?.getAttribute("aria-hidden") === "false", "FB-79：点 Agent 排列菜单内选项生效且不触发岛收起");
    const activeRadio = find<HTMLButtonElement>(".agent-arrange__menu [role='radiogroup'] [role='radio'][aria-checked='true']");
    if (activeRadio) {
      await act(async () => {
        activeRadio.focus();
        activeRadio.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
      });
    }
    check(arrangePicked.length === 2, "DisplayPopover：radiogroup 内按方向键可切换选项");
    const resetBtn = find<HTMLButtonElement>(".agent-arrange__menu .display-popover__reset");
    check(Boolean(resetBtn), "DisplayPopover：非默认配置时显示恢复默认按钮");
    await act(async () => { resetBtn?.click(); });
    check(arrangePicked.length === 3 && arrangePicked[2].includes('"agentSessionView":"focused"'), "DisplayPopover：点击恢复默认回调默认排列配置");
    await act(async () => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    check(!find(".agent-arrange__menu[role='dialog']") && document.activeElement === find(".agent-arrange button"), "DisplayPopover：按 Esc 关闭并将焦点归还触发胶囊");
    await press(find(".agent-arrange button")!);
    check(await until(() => Boolean(find(".agent-arrange__menu[role='dialog']"))), "收起联动检查：再次打开 Agent 排列弹窗");
    await collapseByHoverLeave();
    check(!find(".agent-arrange__menu[role='dialog']"), "收起联动检查：岛收起时内联 Agent 排列弹窗立即重置");
    await expandAgain();
    check(!find(".agent-arrange__menu[role='dialog']"), "收起联动检查：保活期内再展开岛时 Agent 排列弹窗不残留");

    await act(async () => { find<HTMLButtonElement>(".select-control__trigger")!.click(); });
    check(await until(() => Boolean(find(".select-control__menu[role='listbox']"))), "收起联动检查：SelectControl 下拉列表已打开");
    const panelRect = find("#island-panel")!.getBoundingClientRect();
    await pressAt(Math.round(panelRect.right - 24), Math.round(panelRect.bottom - 24));
    check(!find(".select-control__menu[role='listbox']"), "收起联动检查：SelectControl 打开时点岛内空白只关闭下拉");
    check(find("#island-panel")?.getAttribute("aria-hidden") === "false", "收起联动检查：SelectControl 点空白关闭下拉后展开岛不收起");

    await act(async () => { find<HTMLButtonElement>(".select-control__trigger")!.click(); });
    check(await until(() => Boolean(find(".select-control__menu[role='listbox']"))), "收起联动检查：再次打开 SelectControl 下拉列表");
    const closesBefore = getIslandMenuCloseCalls();
    await collapseByHoverLeave();
    check(!find(".select-control__menu[role='listbox']"), "收起联动检查：岛收起时 SelectControl 下拉列表同步关闭");
    check(getIslandMenuCloseCalls() > closesBefore, "收起联动检查：岛收起时同步通知关闭独立岛菜单窗口");

    const headerFeatures: IslandFeatures = { ...features, agents: true, qq: true, translation: true };
    await mount(<ArrangeProviderFixture />, headerFeatures);
    const leadButton = () => find<HTMLElement>(".island__header .window-actions--lead .icon-button");
    check(await until(() => Boolean(leadButton())), "FB-79：页头前置操作区含消息/翻译按钮");
    const leadLeftBefore = leadButton()!.getBoundingClientRect().left;
    await act(async () => { setShellPage?.("agents"); });
    check(await until(() => Boolean(find("#island-panel .agent-arrange button"))), "FB-79：切到 Agent 页后内容区显示布局切换胶囊");
    const leadLeftAfter = leadButton()!.getBoundingClientRect().left;
    check(
      !find(".island__header .agent-arrange")
        && Math.abs(leadLeftAfter - leadLeftBefore) < 0.5,
      "FB-79：切到 Agent 页时布局切换移至内容区，不占顶栏也不顶偏消息/翻译按钮",
    );
    await press(find("#island-panel .agent-arrange button")!);
    check(
      await until(() => {
        const menu = find(".agent-arrange__menu[role='dialog']");
        const panel = find("#island-panel");
        return Boolean(menu && panel && menuFitsPanel(menu, panel));
      }, 1500),
      "FB-79：默认 560px 岛宽下点布局切换胶囊，全部布局/排序/分组/动效选项完整落在岛内",
    );
    await act(async () => {
      setShellWidth?.(360);
    });
    await press(find("#island-panel .agent-arrange button")!);
    await press(find("#island-panel .agent-arrange button")!);
    check(
      await until(() => {
        const menu = find(".agent-arrange__menu[role='dialog']");
        const panel = find("#island-panel");
        return Boolean(menu && panel && menuFitsPanel(menu, panel));
      }, 1500),
      "FB-79：窄岛宽 360px 下点布局切换胶囊，选项自动换行且不溢出左右边界",
    );

    const clipUpdates: string[] = [];
    const titleLayouts: string[] = [];
    await mount(
      <div>
        <ClipboardTitleBar pinned={false} expanded={false} layout="standard" onLayoutChange={(next) => { titleLayouts.push(next); }} onTogglePin={noop} onToggleExpanded={noop} onClose={noop} />
        <ClipboardHistoryPanel
          snapshot={{
            items: [{ id: "c1", kind: "text", hash: "h1", createdAt: 1000, copiedAt: 1000, preview: "Hello Fuyu", text: "Hello Fuyu" }],
            settings: {
              enabled: true,
              captureImages: true,
              maxItems: 50,
              shortcut: "Alt+V",
              shortcutEnabled: true,
              openIn: "island",
              popupPosition: "cursor",
              autoPaste: false,
              terminalImagePath: false,
              retentionDays: 7,
              skipSensitive: true,
              winV: false,
              secrets: "mask",
              excludedApps: [],
              captureFiles: true,
              captureHtml: true,
              ocr: false,
              forgetCleared: true,
              secretExpiryMinutes: 15,
              maxTextKb: 512,
              recordRemote: false,
              pinFavorites: false,
            },
          }}
          onCopyItem={() => true}
          onToggleFavorite={noop}
          onUpdateNote={() => true}
          onDeleteItem={noop}
          onClear={noop}
          onUpdateSettings={(patch) => { clipUpdates.push(JSON.stringify(patch)); }}
        />
      </div>,
    );
    const titlePill = find<HTMLButtonElement>(".clipboard-titlebar .island-view-pill");
    check(Boolean(titlePill), "剪贴板独立窗顶栏渲染布局切换 ViewPill");
    await act(async () => { titlePill!.click(); });
    const wideOpt = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitemradio']")].find((item) => item.textContent?.includes("宽屏"));
    check(Boolean(wideOpt), "剪贴板独立窗布局菜单以 menuitemradio 展示标准与宽屏");
    await act(async () => { wideOpt!.click(); });
    check(titleLayouts.join() === "wide" && !document.querySelector(".row-menu[role='menu']"), "剪贴板独立窗单维布局点选即生效并关闭菜单");
    const clipPill = find<HTMLButtonElement>(".island-list-bar .clipboard-view-pill.island-view-pill");
    check(Boolean(clipPill), "剪贴板岛内页头在更多按钮前渲染显示选项 ViewPill");
    await act(async () => { clipPill!.click(); });
    const clipRadios = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitemradio']")];
    const clipChecks = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitemcheckbox']")];
    check(clipRadios.length === 3 && clipRadios[0].getAttribute("aria-checked") === "true" && clipChecks.length === 1 && clipChecks[0].getAttribute("aria-checked") === "false", "剪贴板岛内显示菜单分组展示敏感信息单选与置顶收藏开关");
    await act(async () => { clipChecks[0].click(); });
    check(clipUpdates.some((entry) => entry.includes('"pinFavorites":true')) && Boolean(document.querySelector(".row-menu[role='menu']")), "剪贴板岛内多组显示菜单点选开关后保持展开便于连调");
    await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    check(await until(() => Boolean(find("[role='listitem'] button[aria-haspopup='menu']"))), "收起联动检查：剪贴板页已渲染");
    await act(async () => { find<HTMLButtonElement>("[role='listitem'] button[aria-haspopup='menu']")!.click(); });
    check(await until(() => Boolean(document.querySelector(".row-menu[role='menu']"))), "收起联动检查：剪贴板行菜单已打开");
    const transformItem = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitem']")].find((item) => /转换后复制|Copy transformed/.test(item.textContent ?? ""));
    check(Boolean(transformItem), "收起联动检查：剪贴板行菜单含文本转换项");
    await press(transformItem!);
    check(await until(() => Boolean(find(".clipboard-panel[role='dialog']"))), "收起联动检查：剪贴板工具弹层已打开");
    await collapseByHoverLeave();
    check(!find(".clipboard-panel[role='dialog']"), "收起联动检查：岛自动收起时剪贴板工具弹层同步关闭");

    const delayedSeconds: number[] = [];
    await mount(<ScreenshotHeaderFixture onDelay={(s) => delayedSeconds.push(s)} />, { ...features, screenshots: true });
    const shotButton = () => find<HTMLElement>(".island__header .island-screenshot-button");
    check(await until(() => Boolean(shotButton())), "截图延时菜单检查：页头渲染截图按钮");
    const delayMenuFits = () => {
      const menu = find(".island-screenshot-delay-menu[role='menu']");
      const panel = find("#island-panel");
      if (!menu || !panel || menu.closest(".island__surface")) return false;
      const m = menu.getBoundingClientRect();
      const p = panel.getBoundingClientRect();
      return m.width > 0 && m.height > 0 && m.left >= p.left - 0.5 && m.right <= p.right + 0.5 && m.bottom <= p.bottom + 0.5
        && getComputedStyle(menu).backgroundColor !== "rgba(0, 0, 0, 0)";
    };
    const openDelayMenu = () => act(async () => {
      const spot = centerSpot(shotButton()!);
      shotButton()!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: spot.x, clientY: spot.y }));
    });
    await openDelayMenu();
    check(await until(delayMenuFits, 1500), "截图延时菜单检查：右键截图按钮打开的延时菜单通过 Portal 钳制在面板内且底色不透明");
    await act(async () => { setShellWidth?.(340); });
    check(await until(delayMenuFits, 1500), "截图延时菜单检查：340px 窄岛宽下延时菜单仍完整落在面板内");
    await collapseByHoverLeave();
    check(!find(".island-screenshot-delay-menu[role='menu']") && delayedSeconds.length === 0, "截图延时菜单检查：岛收起时延时菜单同步关闭且不误触发延时截图");

    await mount(<MailReaderFixture />);
    check(await until(() => Boolean(find("button[data-mail-id='m1']"))), "收起联动检查：邮件列表已渲染");
    await press(find("button[data-mail-id='m1']")!);
    check(await until(() => Boolean(find(".qq-mail-body a"))), "收起联动检查：进入邮件正文");
    const link = find(".qq-mail-body a")!;
    const linkSpot = centerSpot(link);
    await act(async () => {
      link.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: linkSpot.x, clientY: linkSpot.y }));
    });
    check(await until(() => Boolean(document.querySelector(".qq-mail-link-menu[role='menu']"))), "收起联动检查：右键链接打开复制链接菜单");

    await collapseByHoverLeave();
    check(!document.querySelector(".qq-mail-link-menu[role='menu']"), "收起联动检查：岛自动收起时邮件链接右键菜单同步关闭");
  } finally {
    await act(async () => { reactRoot.unmount(); });
  }
}
