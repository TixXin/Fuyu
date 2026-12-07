import { act, StrictMode, useState, type CSSProperties, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { SelectControl } from "../../src/components/controls/SelectControl";
import { AgentArrangeButton } from "../../src/features/agent-status/AgentArrangeButton";
import type { AgentSettingValues } from "../../src/features/agent-status/agentSettings";
import { agentArrange } from "../../src/features/agent-status/plugin/islandState";
import { MailPanel, useMail } from "../../src/features/messages/mail/MailPanel";
import { useIslandContributions } from "../../src/features/plugin-kernel/useIslandContributions";
import { screenshotIsland } from "../../src/features/screenshot/plugin/islandState";
import { TodoIslandPage } from "../../src/features/todos/island/TodoIslandPage";
import type { TodoPageProps } from "../../src/features/todos/types";
import type { IslandFeatures } from "../../src/windows/island/features";
import { IslandShell } from "../../src/windows/island/IslandShell";
import type { IslandMode, IslandPage } from "../../src/windows/island/types";
import { animationsDone, until } from "./pollUntil";

const noop = () => {};
const SCREENSHOT_HINT = [{ kind: "hint" as const, key: "screenshot.start" }];

function MailReaderFixture() {
  const controller = useMail(false);
  return <MailPanel controller={controller} navigation={null} />;
}

function AgentsHeaderFixture({ onArrange, onDelay }: { onArrange: (patch: Partial<AgentSettingValues>) => void; onDelay: (seconds: number) => void }) {
  const [state, setState] = useState<Pick<AgentSettingValues, "agentSessionView" | "agentSessionSort" | "agentSessionGroup">>({
    agentSessionView: "split",
    agentSessionSort: "status",
    agentSessionGroup: "none",
  });
  agentArrange.useProvide({
    view: state.agentSessionView,
    sort: state.agentSessionSort,
    group: state.agentSessionGroup,
    onChange: (patch) => {
      onArrange(patch);
      setState((prev) => ({ ...prev, ...patch }));
    },
  });
  screenshotIsland.useProvide({
    recording: null,
    delay: null,
    notice: null,
    peek: null,
    openHistory: null,
    startDelayed: onDelay,
  });
  useIslandContributions("fuyu.screenshots", "test-header-delay", SCREENSHOT_HINT);
  return <div style={{ padding: 12 }}>agents fixture</div>;
}

type FrameOptions = {
  page?: IslandPage;
  frameFeatures?: IslandFeatures;
  width?: number;
  scale?: number;
  taskbarLight?: boolean;
};

type CollapseOverlayContext = {
  root: HTMLElement;
  features: IslandFeatures;
  todoProps: TodoPageProps;
  check: (condition: unknown, label: string) => void;
  pressAt: (x: number, y: number) => Promise<Element>;
  centerSpot: (element: Element) => { x: number; y: number };
};

export async function runCollapseOverlayChecks({ root, features, todoProps, check, pressAt, centerSpot }: CollapseOverlayContext) {
  const reactRoot = createRoot(root);
  const find = <T extends Element = HTMLElement>(selector: string) => root.querySelector<T>(selector);
  const press = (element: Element) => {
    const spot = centerSpot(element);
    return pressAt(spot.x, spot.y);
  };
  let setShellMode: ((mode: IslandMode) => void) | null = null;
  let setFrameOptions: ((options: FrameOptions) => void) | null = null;

  function CollapsibleFrame({ children, initial }: { children: ReactNode; initial?: FrameOptions }) {
    const [mode, setMode] = useState<IslandMode>("expanded");
    const [opts, setOpts] = useState<FrameOptions>(initial ?? {});
    setShellMode = setMode;
    setFrameOptions = setOpts;
    const scale = opts.scale ?? 1;
    const width = opts.width ?? 560;
    const shell = (
      <IslandShell
        mode={mode} page={opts.page ?? "todo"} isTucked={false} isDetached={true} showTitle={false}
        showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled" features={opts.frameFeatures ?? features}
        onOpenPage={() => setMode("expanded")} onPageChange={noop} onWindowDragStart={noop} onCollapse={() => setMode("collapsed")}
        onResetPosition={noop} minimizesToTray onMinimize={noop} onOpenSettings={noop} onOpenTranslator={noop} onTuck={noop} onReveal={noop}
        pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}
      >
        {children}
      </IslandShell>
    );
    return (
      <div
        className={`stage stage--${mode}`}
        style={{ "--expanded-island-width": `${width}px`, "--island-scale": scale, "--island-expanded-scale": scale } as CSSProperties}
      >
        <div className={opts.taskbarLight ? "island-light" : undefined} style={{ display: "contents" }}>{shell}</div>
      </div>
    );
  }

  let mountSeq = 0;
  const waitExpanded = (label: string) =>
    until(() => Boolean(find("#island-panel[aria-hidden='false']")) && animationsDone(root), 4000).then((ok) => check(ok, label));
  const mount = async (view: ReactNode, initial?: FrameOptions) => {
    mountSeq += 1;
    await act(async () => { reactRoot.render(<StrictMode><CollapsibleFrame key={mountSeq} initial={initial}>{view}</CollapsibleFrame></StrictMode>); });
    await waitExpanded("收起联动检查：测试壳展开就绪");
  };
  const collapseByHoverLeave = () => act(async () => { setShellMode?.("collapsed"); });
  const expandAgain = async () => {
    await act(async () => { setShellMode?.("expanded"); });
    await waitExpanded("收起联动检查：再次展开就绪");
  };
  const insidePanel = (menu: Element | null) => {
    const panel = find("#island-panel");
    if (!menu || !panel) return false;
    const m = menu.getBoundingClientRect();
    const p = panel.getBoundingClientRect();
    return m.width > 0 && m.height > 0 && m.left >= p.left - 0.5 && m.right <= p.right + 0.5 && m.top >= p.top - 0.5 && m.bottom <= p.bottom + 0.5;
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

    await mount(
      <div style={{ padding: 12, display: "flex", gap: 12 }}>
        <AgentArrangeButton view="split" sort="status" group="none" onChange={noop} />
        <SelectControl value="auto" options={[{ value: "auto", label: "自动" }, { value: "en", label: "English" }]} ariaLabel="语言" onChange={noop} />
      </div>,
    );
    check(await until(() => Boolean(find(".agent-arrange button") && find(".select-control__trigger"))), "收起联动检查：排列按钮与下拉控件已渲染");
    await press(find(".agent-arrange button")!);
    check(await until(() => Boolean(find(".agent-arrange__menu[role='dialog']"))), "收起联动检查：Agent 排列弹窗已打开");
    await collapseByHoverLeave();
    check(!find(".agent-arrange__menu[role='dialog']"), "收起联动检查：岛收起时内联 Agent 排列弹窗立即重置");
    await expandAgain();
    check(!find(".agent-arrange__menu[role='dialog']"), "收起联动检查：保活期内再展开岛时 Agent 排列弹窗不残留");

    await act(async () => { find<HTMLButtonElement>(".select-control__trigger")!.click(); });
    check(await until(() => Boolean(find(".select-control__menu[role='listbox']"))), "收起联动检查：SelectControl 下拉列表已打开");
    await collapseByHoverLeave();
    check(!find(".select-control__menu[role='listbox']"), "收起联动检查：岛收起时 SelectControl 下拉列表同步关闭");

    const arrangePatches: Partial<AgentSettingValues>[] = [];
    const delayedSeconds: number[] = [];
    const agentFeatures: IslandFeatures = { ...features, agents: true, screenshots: true };
    await mount(
      <AgentsHeaderFixture onArrange={(patch) => arrangePatches.push(patch)} onDelay={(s) => delayedSeconds.push(s)} />,
      { page: "agents", frameFeatures: agentFeatures, width: 560 },
    );
    check(await until(() => Boolean(find(".window-actions--lead .agent-arrange button") && find(".window-actions--lead .island-screenshot-button"))), "页头排列菜单检查：非刘海页头左侧操作区渲染排列与截图按钮");

    await press(find(".window-actions--lead .agent-arrange button")!);
    check(await until(() => {
      const menu = find(".agent-arrange__menu[role='dialog']");
      return Boolean(menu && !menu.closest(".island__surface") && insidePanel(menu));
    }), "页头排列菜单检查：560px 非刘海页头打开排列菜单通过 Portal 挂载并完整落在面板边界内");

    await press(find(".agent-arrange__menu button[role='radio'][aria-checked='false']")!);
    check(arrangePatches.length === 1 && Boolean(find(".agent-arrange__menu[role='dialog']")) && find("#island-panel")?.getAttribute("aria-hidden") === "false", "页头排列菜单检查：点击菜单选项正常更新配置且不误收起菜单或岛屿");

    await act(async () => { setFrameOptions?.({ page: "agents", frameFeatures: agentFeatures, width: 340 }); });
    check(await until(() => insidePanel(find(".agent-arrange__menu[role='dialog']"))), "页头排列菜单检查：340px 窄宽面板下选项自动折行且完整落在面板边界内");

    await act(async () => { setFrameOptions?.({ page: "agents", frameFeatures: agentFeatures, width: 560, scale: 1.4, taskbarLight: true }); });
    check(await until(() => {
      const menu = find(".agent-arrange__menu[role='dialog']");
      const activeOption = menu?.querySelector<HTMLElement>(".agent-arrange__option--on");
      return Boolean(menu?.classList.contains("island-light") && insidePanel(menu) && activeOption && getComputedStyle(activeOption).color !== "rgb(255, 255, 255)");
    }), "页头排列菜单检查：1.4 倍展开缩放与浅色面板下排列菜单不越界且选中项深色可读");

    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    check(!find(".agent-arrange__menu[role='dialog']"), "页头排列菜单检查：按 Esc 关闭排列菜单");

    const shotBtn = find(".window-actions--lead .island-screenshot-button")!;
    const shotSpot = centerSpot(shotBtn);
    await act(async () => {
      shotBtn.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: shotSpot.x, clientY: shotSpot.y }));
    });
    check(await until(() => {
      const delayMenu = find(".island-screenshot-delay-menu[role='menu']");
      return Boolean(delayMenu && !delayMenu.closest(".island__surface") && insidePanel(delayMenu) && getComputedStyle(delayMenu).backgroundColor !== "rgba(0, 0, 0, 0)");
    }), "页头排列菜单检查：同胞截图延时右键菜单通过 Portal 钳制在面板内且底色不透明");
    await collapseByHoverLeave();
    check(!find(".island-screenshot-delay-menu[role='menu']") && delayedSeconds.length === 0, "页头排列菜单检查：岛收起时截图延时菜单同步关闭");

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
