import { act, StrictMode } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import type { AgentSessionView } from "../../../src/desktop/ui/features/agent-status/agentSettings";

type Context = { root: Root; sessions: AgentSessionSummary[]; check: (condition: unknown, label: string) => void };

const render = async (root: Root, list: AgentSessionSummary[], view: AgentSessionView) => {
  await act(async () => {
    root.render(<StrictMode><I18nProvider><AgentSessionsPanel sort="recent" sessions={list} hostDisplay="both" view={view} /></I18nProvider></StrictMode>);
    await new Promise((resolve) => setTimeout(resolve, 30));
  });
};
const row = (key: string) => document.querySelector<HTMLElement>(`[data-session-key="${key}"]`);
const meter = (key: string) => row(key)?.querySelector<HTMLElement>(".agent-session__context") ?? null;

export async function checkContextMeter({ root, sessions, check }: Context) {
  const list: AgentSessionSummary[] = [
    { ...sessions[0], contextTokens: 139_960, contextPercent: 14, todos: { done: 1, total: 3, current: "写解析" } },
    { ...sessions[1], contextTokens: 250_000, contextPercent: 93 },
    { ...sessions[2], phase: "running", contextTokens: 5_000, contextPercent: null },
  ];
  await render(root, list, "focused");
  const first = meter("claudeCode:a");
  check(first?.getAttribute("role") === "meter" && first.getAttribute("aria-valuenow") === "14" && first.textContent === "上下文14%",
    `会话卡片的状态里显示「上下文」字样、占用细条和百分比：${first?.textContent}`);
  check(first?.getAttribute("title") === "上下文已用 14%（140k tokens）", `悬停说明写出占比和 token 数：${first?.getAttribute("title")}`);
  const track = first?.querySelector<HTMLElement>(".agent-context__track")?.getBoundingClientRect();
  const fill = first?.querySelector<HTMLElement>(".agent-context__fill")?.getBoundingClientRect();
  check(track && fill && track.height <= 4 && Math.abs(fill.width - track.width * 0.14) < 1, `进度条是细条，填充长度按占比：${fill?.width} / ${track?.width}`);
  const status = row("claudeCode:a")?.querySelector(".agent-focused__status")?.textContent ?? "";
  check(status.includes("2 个子 Agent") && status.includes("1/3 步") && status.includes("14%"), `子代理数、待办进度和上下文放在一起：${status}`);
  check(meter("codex:b")?.classList.contains("agent-context--high"), "占用 90% 以上换成告警色");
  check(row("claudeCode:c") && !meter("claudeCode:c"), "拿不到占比的会话不显示进度条");
  const panel = document.querySelector<HTMLElement>(".agent-sessions")!;
  check(panel.scrollWidth <= panel.clientWidth, "加了进度条不撑出横向滚动");

  await render(root, list, "bento");
  check(meter("claudeCode:a")?.textContent === "上下文14%", "双列卡片视图同样显示上下文占用");

  const withBg: AgentSessionSummary[] = [
    { ...sessions[0], phase: "running", backgroundTasks: 1, contextTokens: 230_000, contextPercent: 23, turnStartedAt: null },
    { ...sessions[1], phase: "completed", replyMarker: "background", backgroundTasks: 0, contextTokens: 110_000, contextPercent: 11, turnStartedAt: sessions[1].updatedAt - 10_000 },
  ];
  await render(root, withBg, "minimal");
  const bgStatus = row("claudeCode:a")?.querySelector<HTMLElement>(".agent-minimal__status");
  const bgChildren = bgStatus ? [...bgStatus.children] : [];
  check(
    bgChildren.length === 2
      && bgChildren[0].classList.contains("agent-session__background")
      && bgChildren[1].classList.contains("agent-session__context")
      && !bgStatus?.textContent?.includes("·"),
    `后台任务胶囊排在上下文前且不夹多余中点：${bgStatus?.textContent}`,
  );
  check(
    !row("codex:b")?.querySelector(".agent-session__elapsed"),
    "已结束但带后台标记的会话不再在运行态下显示自相矛盾的「用时」",
  );

  await render(root, list, "split");
  const chip = () => document.querySelector<HTMLElement>(".agent-split__detail .agent-context");
  check(chip()?.textContent === "上下文14%", "双栏工作台的详情里显示上下文占用");
  await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".agent-split__item")].find((item) => item.textContent?.includes("Nexus"))?.click(); });
  check(!chip() && document.querySelector(".agent-split__detail")?.textContent?.includes("5k tokens"), "没有占比时双栏详情照旧只写 token 数");
}
