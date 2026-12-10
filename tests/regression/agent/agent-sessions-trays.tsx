import { act, StrictMode } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { getAgentPageExpandedHeight } from "../../../src/desktop/ui/features/agent-status/islandLayout";
import { sampleSubagents } from "./agent-sessions-subagents";

type Context = { root: Root; fixture: HTMLElement; sessions: AgentSessionSummary[]; chromeHeight: number };

const TOOL = { name: "Bash", detail: "python3 - <<'PYEOF' p='test/services.test.mjs'" };

function traySessions(sessions: AgentSessionSummary[], now: number): AgentSessionSummary[] {
  const parent: AgentSessionSummary = { ...sessions[0], currentTool: TOOL, subagentList: sampleSubagents(now) };
  const child = (id: string, title: string, phase: AgentSessionSummary["phase"], ago: number): AgentSessionSummary => ({
    ...sessions[2], sessionId: id, parentId: parent.sessionId, title, phase, updatedAt: now - ago, subagents: 0,
  });
  const solo: AgentSessionSummary = {
    ...sessions[1], subagentList: [{ ...sampleSubagents(now)[1], id: "solo-agent", description: "Find existing Rust system event code", background: true }],
  };
  return [parent, child("tray-1", "E88.2 插件作者侧：AI 写插件、预览、发布", "running", 40_000), child("tray-2", "已经做完的子会话", "completed", 90_000), solo, sessions[2]];
}

const box = (element: Element | null | undefined) => element!.getBoundingClientRect();
const parentItem = () => document.querySelector<HTMLLIElement>('.agent-sessions__list > li[data-session-key="claudeCode:a"]')!;
const subagentToggle = (item: Element) => item.querySelector<HTMLButtonElement>(".agent-subagents:not(.agent-session-children) .agent-subagents__toggle")!;
const childToggle = (item: Element) => item.querySelector<HTMLButtonElement>(".agent-session-children .agent-subagents__toggle")!;

async function mount(root: Root, list: AgentSessionSummary[]) {
  await act(async () => {
    root.render(<StrictMode><I18nProvider><AgentSessionsPanel sort="recent" sessions={list} hostDisplay="both" showActivity /></I18nProvider></StrictMode>);
    await new Promise((resolve) => setTimeout(resolve, 30));
  });
}

async function toggleTrays() {
  const item = parentItem();
  await act(async () => { subagentToggle(item).click(); });
  await act(async () => { childToggle(parentItem()).click(); });
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 300)); });
}

export async function renderTrays({ root, fixture, sessions, chromeHeight }: Context) {
  const params = new URLSearchParams(location.search);
  if (params.has("light")) {
    document.documentElement.classList.add("island-light");
    document.body.style.background = "#f2f2f5";
    fixture.style.setProperty("--island-ink-rgb", "24, 24, 30");
  }
  fixture.style.width = params.has("narrow") ? "360px" : "";
  fixture.style.height = `${getAgentPageExpandedHeight(6) - chromeHeight}px`;
  await mount(root, traySessions(sessions, Date.now()));
  if (!params.has("closed")) await toggleTrays();
}

export async function checkTrays({ root, fixture, sessions, chromeHeight }: Context, check: (condition: unknown, label: string) => void) {
  fixture.style.height = `${getAgentPageExpandedHeight(6) - chromeHeight}px`;
  await mount(root, traySessions(sessions, Date.now()));
  const card = () => box(parentItem().querySelector(".agent-session"));
  const strip = () => box(subagentToggle(parentItem()));
  const attached = (a: DOMRect, b: DOMRect) => Math.abs(a.top - b.bottom) <= 1 && Math.abs(a.left - b.left) <= 1 && Math.abs(a.width - b.width) <= 1;

  check(attached(strip(), card()) && Math.abs(strip().height - box(childToggle(parentItem())).height) <= 1,
    `子 Agent 按钮和子会话按钮一样，是贴在父卡片底下、和卡片同宽的一条：卡片 ${card().left},${card().bottom},${card().width} 按钮 ${strip().left},${strip().top},${strip().width}`);
  check(attached(box(childToggle(parentItem())), strip()), "同时有两种分组时，子 Agent 那条在上，子会话那条紧接在它下面");
  const cardRadius = getComputedStyle(parentItem().querySelector(".agent-session")!).borderBottomLeftRadius;
  check(cardRadius === "0px" && getComputedStyle(childToggle(parentItem())).borderBottomLeftRadius !== "0px" && getComputedStyle(subagentToggle(parentItem())).borderBottomLeftRadius === "0px",
    `卡片和两条托盘连成一体：只有最下面一条带底圆角（卡片底角 ${cardRadius}）`);

  const solo = document.querySelector<HTMLLIElement>('.agent-sessions__list > li[data-session-key="codex:b"]')!;
  const soloCard = box(solo.querySelector(".agent-session"));
  check(attached(box(subagentToggle(solo)), soloCard) && getComputedStyle(subagentToggle(solo)).borderBottomLeftRadius !== "0px",
    "只有子 Agent 的卡片，按钮单独贴在卡片底下，自己带底圆角");

  await toggleTrays();
  const rows = [...parentItem().querySelectorAll<HTMLElement>(".agent-subagent")];
  const tray = box(parentItem().querySelector(".agent-subagents__list"));
  check(rows.length === 2 && Math.abs(tray.left - card().left) <= 1 && Math.abs(tray.width - card().width) <= 1 && Math.abs(tray.top - strip().bottom) <= 1,
    "展开的子 Agent 列表放在和父卡片同宽的托盘里，紧接在按钮下面");
  check(rows.every((row) => box(row).height <= 24) && getComputedStyle(rows[0], "::before").borderLeftStyle === "solid",
    "子 Agent 仍是一行一个，左边用和子会话一样的竖线接进来");
  check(attached(box(childToggle(parentItem())), tray), "子 Agent 展开后，子会话那条接在子 Agent 列表下面");
  const firstChild = document.querySelector<HTMLLIElement>('.agent-sessions__list > li[data-session-key="claudeCode:tray-1"]')!;
  check(Math.abs(box(firstChild).left - card().left) <= 1 && box(firstChild).top <= box(childToggle(parentItem())).bottom + 1,
    "子会话托盘接在子会话那条下面，和父卡片对齐");
  const list = document.querySelector<HTMLElement>(".agent-sessions__list")!;
  check(list.scrollWidth <= list.clientWidth && rows.every((row) => row.scrollWidth <= row.clientWidth + 1), "两种托盘都不撑出横向滚动");

  fixture.style.width = "360px";
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  const narrowRows = [...parentItem().querySelectorAll<HTMLElement>(".agent-subagent")];
  check(narrowRows.every((row) => row.scrollWidth <= row.clientWidth + 1 && box(row).right <= card().right) && list.scrollWidth <= list.clientWidth,
    "窄岛时子 Agent 行和按钮也不溢出");
  fixture.style.width = "";
  await toggleTrays();
  check(subagentToggle(parentItem()).getAttribute("aria-expanded") === "false" && childToggle(parentItem()).getAttribute("aria-expanded") === "false", "再点一下两处都收起");
}
