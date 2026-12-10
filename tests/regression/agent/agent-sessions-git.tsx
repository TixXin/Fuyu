import { act, StrictMode } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import type { AgentSessionView } from "../../../src/desktop/ui/features/agent-status/agentSettings";
import type { AgentGitState } from "../../../src/desktop/ui/features/agent-status/git/api";
import { until } from "../shared/pollUntil";

type Context = { root: Root; sessions: AgentSessionSummary[]; check: (condition: unknown, label: string) => void };
type Call = { command: string; payload: Record<string, unknown> };

const states = new Map<string, AgentGitState | null>();
const calls: Call[] = [];
const copied: string[] = [];

export function gitIpc(command: string, payload: unknown) {
  const args = (payload ?? {}) as Record<string, unknown>;
  if (command === "get_agent_session_git_state") {
    calls.push({ command, payload: args });
    return states.get(String(args.cwd)) ?? null;
  }
  if (command === "open_agent_session_pr" || command === "plugin:opener|open_url") {
    calls.push({ command, payload: args });
    return null;
  }
  return undefined;
}

const render = async (root: Root, list: AgentSessionSummary[], view: AgentSessionView) => {
  await act(async () => {
    root.render(<StrictMode><I18nProvider><AgentSessionsPanel sort="recent" sessions={list} hostDisplay="both" view={view} /></I18nProvider></StrictMode>);
    await new Promise((resolve) => setTimeout(resolve, 30));
  });
};
const row = (key: string) => document.querySelector<HTMLElement>(`[data-session-key="${key}"]`);
const git = (key: string) => row(key)?.querySelector<HTMLElement>(".agent-git") ?? null;
const button = (scope: ParentNode | null | undefined, label: string) =>
  [...(scope?.querySelectorAll<HTMLButtonElement>(".agent-git__button") ?? [])].find((item) => item.textContent?.includes(label));
const asked = (cwd: string) => calls.some((call) => call.command === "get_agent_session_git_state" && call.payload.cwd === cwd);

export async function checkGitActions({ root, sessions, check }: Context) {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => { copied.push(text); } } });
  const blog = "E:\\Projects\\Density";
  states.set(blog, { branch: "feat/density", onDefaultBranch: false, unpushed: 2, pushCommand: "git push -u origin feat/density", canOpenPr: true, pullRequest: null });
  states.set("E:\\Projects\\Orbit", {
    branch: "fix/tray", onDefaultBranch: false, unpushed: 0, pushCommand: null, canOpenPr: false,
    pullRequest: { number: 12, url: "https://github.com/o/orbit/pull/12", draft: false, checks: "failing" },
  });
  states.set("E:\\Projects\\Pushed", { branch: "feat/pushed", onDefaultBranch: false, unpushed: 0, pushCommand: null, canOpenPr: true, pullRequest: null });
  const base = sessions[2];
  const list: AgentSessionSummary[] = [
    sessions[0],
    { ...base, sessionId: "unpushed", cwd: blog },
    { ...base, sessionId: "pr", cwd: "E:\\Projects\\Orbit", title: "托盘修复", updatedAt: base.updatedAt - 1000 },
    { ...base, sessionId: "pushed", cwd: "E:\\Projects\\Pushed", title: "已推的分支", updatedAt: base.updatedAt - 2000 },
    { ...base, sessionId: "nogh", cwd: "E:\\Projects\\NoGh", title: "没装 gh", updatedAt: base.updatedAt - 3000 },
    { ...base, sessionId: "remote", cwd: "/srv/app", remoteHost: "devbox", title: "远程会话", updatedAt: base.updatedAt - 4000 },
  ];

  await render(root, list, "focused");
  await until(() => git("claudeCode:unpushed") && git("claudeCode:pr"));
  const blogGit = git("claudeCode:unpushed");
  const blogBtn = row("claudeCode:unpushed")!.querySelector<HTMLElement>(".agent-session")!.getBoundingClientRect();
  const blogChip = blogGit!.querySelector<HTMLElement>(".agent-git__chip")!.getBoundingClientRect();
  const blogContentLeft = row("claudeCode:unpushed")!.querySelector<HTMLElement>(".agent-v__proj, .agent-v__title")!.getBoundingClientRect().left;
  check(
    blogChip.top >= blogBtn.bottom - 1 && Math.abs(blogChip.left - blogContentLeft) <= 4,
    `分层聚焦里 Git 附行不压进已完成行底边且对齐内容左轴（rowBottom=${Math.round(blogBtn.bottom)}, chipTop=${Math.round(blogChip.top)}, contentLeft=${Math.round(blogContentLeft)}, chipLeft=${Math.round(blogChip.left)}）`,
  );
  check(blogGit?.textContent?.includes("2 个提交没推") && button(blogGit, "开 PR"), `有没推的提交时出「开 PR」：${blogGit?.textContent}`);
  const ci = button(git("claudeCode:pr"), "看 CI");
  check(ci?.textContent?.includes("#12") && ci.textContent.includes("失败") && ci.classList.contains("agent-git__ci--failing"), `已经有 PR 时出「看 CI」并显示状态：${ci?.textContent}`);
  check(!button(git("claudeCode:pr"), "开 PR"), "已经有 PR 时不再出「开 PR」");
  check(!git("claudeCode:nogh") && asked("E:\\Projects\\NoGh"), "没装 gh 或不是仓库（命令返回空）时什么都不显示");
  check(!git("claudeCode:a") && !asked(sessions[0].cwd!), "运行中的会话不查 git，也不显示");
  check(!git("claudeCode:remote") && !asked("/srv/app"), "SSH 远程会话不查 git，也不显示");
  const askedSince = calls.find((call) => call.payload.cwd === blog)?.payload.since;
  check(askedSince === base.updatedAt, `查询带上会话最后活动时间，Rust 侧据此决定能不能用缓存：${String(askedSince)}`);
  const panel = document.querySelector<HTMLElement>(".agent-sessions")!;
  check(panel.scrollWidth <= panel.clientWidth, "加了按钮不撑出横向滚动");

  await act(async () => { button(git("claudeCode:unpushed"), "开 PR")?.click(); });
  await until(() => row("claudeCode:unpushed")?.querySelector(".agent-session__not-found"));
  check(copied[copied.length - 1] === "git push -u origin feat/density", `分支还有提交没推时不替用户推，复制推送命令：${copied[copied.length - 1]}`);
  check(row("claudeCode:unpushed")?.textContent?.includes("推送命令已复制"), "并在这一行提示先推送");
  check(!calls.some((call) => call.command === "open_agent_session_pr" && call.payload.cwd === blog), "没推完时不调用 gh 开 PR");

  await act(async () => { button(git("claudeCode:pushed"), "开 PR")?.click(); });
  await until(() => calls.some((call) => call.command === "open_agent_session_pr"));
  check(calls.some((call) => call.command === "open_agent_session_pr" && call.payload.cwd === "E:\\Projects\\Pushed"), "分支推过、还没 PR 时，「开 PR」交给 gh 在浏览器里打开");

  await act(async () => { button(git("claudeCode:pr"), "看 CI")?.click(); });
  await until(() => calls.some((call) => call.command === "plugin:opener|open_url"));
  const opened = calls.find((call) => call.command === "plugin:opener|open_url")?.payload.url;
  check(opened === "https://github.com/o/orbit/pull/12/checks", `「看 CI」打开 PR 的 checks 页：${String(opened)}`);

  await render(root, list, "bento");
  check(await until(() => button(git("claudeCode:pr"), "看 CI")), "双列卡片视图同样显示 PR 按钮");

  await render(root, list, "split");
  await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".agent-split__item")].find((item) => item.textContent?.includes("Nexus"))?.click(); });
  await until(() => document.querySelector(".agent-split__detail .agent-git"));
  check(button(document.querySelector(".agent-split__detail"), "开 PR"), "双栏工作台的详情里显示「开 PR」");
  states.clear();
}
