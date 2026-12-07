import { act, StrictMode, useState, type CSSProperties, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { SelectControl } from "../../src/components/controls/SelectControl";
import { AgentArrangeButton } from "../../src/features/agent-status/AgentArrangeButton";
import { MailPanel, useMail } from "../../src/features/messages/mail/MailPanel";
import { TodoIslandPage } from "../../src/features/todos/island/TodoIslandPage";
import type { TodoPageProps } from "../../src/features/todos/types";
import type { IslandFeatures } from "../../src/windows/island/features";
import { IslandShell } from "../../src/windows/island/IslandShell";
import type { IslandMode } from "../../src/windows/island/types";
import { animationsDone, until } from "./pollUntil";

const noop = () => {};

function MailReaderFixture() {
  const controller = useMail(false);
  return <MailPanel controller={controller} navigation={null} />;
}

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

  function CollapsibleFrame({ children }: { children: ReactNode }) {
    const [mode, setMode] = useState<IslandMode>("expanded");
    setShellMode = setMode;
    return (
      <div className={`stage stage--${mode}`} style={{ "--expanded-island-width": "560px" } as CSSProperties}>
        <IslandShell
          mode={mode} page="todo" isTucked={false} isDetached={true} showTitle={false}
          showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled" features={features}
          onOpenPage={() => setMode("expanded")} onPageChange={noop} onWindowDragStart={noop} onCollapse={() => setMode("collapsed")}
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
  const mount = async (view: ReactNode) => {
    mountSeq += 1;
    await act(async () => { reactRoot.render(<StrictMode><CollapsibleFrame key={mountSeq}>{view}</CollapsibleFrame></StrictMode>); });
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
