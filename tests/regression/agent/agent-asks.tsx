import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { useAgentApprovals, type AgentApprovals } from "../../../src/desktop/ui/features/agent-status/approvals/useAgentApprovals";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import { AgentAskCallers } from "../../../src/desktop/ui/features/agent-status/asks/AgentAskCallers";
import { DEFAULT_AGENT_NOTICE_OPTIONS } from "../../../src/desktop/ui/features/agent-status/notice/noticeOptions";
import { keepImeKeysFromApp } from "../../../src/desktop/ui/lib/imeKey";
import { until } from "../shared/pollUntil";
import "../../../src/desktop/ui/styles/tokens.css";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
window.localStorage.removeItem("fuyu-agent-ask-callers");

const ask = (id: number, extra: Record<string, unknown> = {}) => ({
  id, source: "mcp-claude-code", name: "Claude Code", cwd: "/work/fuyu", title: `要发布第 ${id} 版吗？`, body: null,
  options: [], allowText: false, askedAt: 1, expiresAt: 2, ...extra,
});
const PICK = [{ id: "main", label: "合进 main" }, { id: "branch", label: "开新分支" }];

let pending: unknown[] = [ask(1)];
const calls: { command: string; payload: Record<string, unknown> }[] = [];
mockIPC(
  (command, args) => {
    const payload = (args ?? {}) as Record<string, unknown>;
    calls.push({ command, payload });
    if (command === "get_local_api_asks") return { asks: pending };
    if (command === "agent_approval_pending") return [];
    return null;
  },
  { shouldMockEvents: true },
);

type Island = { mode: "collapsed" | "expanded"; page: string };
let island: Island = { mode: "collapsed", page: "todo" };
let approvals: AgentApprovals | null = null;

function Harness() {
  const [state, changeIsland] = useState<Island>(island);
  island = state;
  const isOpenOnAgents = state.mode === "expanded" && state.page === "agents";
  approvals = useAgentApprovals({
    enabled: false,
    isOpenOnAgents,
    onOpen: () => changeIsland({ mode: "expanded", page: "agents" }),
    onClose: () => changeIsland((current) => ({ ...current, mode: "collapsed" })),
  });
  return (
    <>
      {isOpenOnAgents && <AgentSessionsPanel sessions={[]} hostDisplay="off" approvals={approvals} notice={DEFAULT_AGENT_NOTICE_OPTIONS} />}
      <div id="settings"><AgentAskCallers /></div>
    </>
  );
}

const results = document.getElementById("results")!;
const messages: string[] = [];
keepImeKeysFromApp();
const check = (condition: unknown, label: string) => {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
};
const card = () => document.querySelector<HTMLElement>("#fixture .agent-ask");
const cardText = () => card()?.textContent ?? "";
const buttonIn = (selector: string, name: string) => [...document.querySelectorAll<HTMLButtonElement>(selector)].find((item) => (item.querySelector(".agent-notice__label")?.textContent ?? item.textContent) === name);
const action = (name: string) => buttonIn("#fixture .agent-notice__button", name);
const option = (name: string) => buttonIn("#fixture .agent-question__option", name);
const click = (target: HTMLElement | undefined) => act(async () => { target?.click(); });
const send = (asks: unknown[]) => act(async () => { pending = asks; await emit("local-api-asks", { asks }); });
const last = (command: string) => [...calls].reverse().find((call) => call.command === command)?.payload;
const callers = () => JSON.parse(window.localStorage.getItem("fuyu-agent-ask-callers") ?? "[]") as { source: string; cwd: string }[];

try {
  await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Harness /></StrictMode>); });
  await until(() => card());
  check(island.mode === "expanded" && island.page === "agents" && card(), "已在等的提问在岛上弹出，即使「在岛上审批」关着");
  check(cardText().includes("允许 Claude Code 在 fuyu 里向你提问吗") && !option("是"), `第一次提问先问是否允许，不先给选项（${cardText()}）`);
  await until(() => !action("拒绝")?.disabled);
  await click(action("拒绝"));
  await until(() => last("close_local_api_ask"));
  check(JSON.stringify(last("close_local_api_ask")) === JSON.stringify({ id: 1, declined: true }), "拒绝把提问以「不允许」关掉");
  check(!card() && island.mode === "collapsed" && callers().length === 0, "拒绝后卡片消失、岛收起，也不记住这个调用方");

  await send([ask(2)]);
  await until(() => !action("允许这一次")?.disabled);
  await click(action("允许这一次"));
  await until(() => option("是"));
  check(option("是") && option("否") && cardText().includes("要发布第 2 版吗"), "允许一次后显示问题，没给选项时是「是 / 否」");
  check(callers().length === 0, "允许一次不记住调用方");
  await click(option("否"));
  await until(() => last("answer_local_api_ask"));
  check(JSON.stringify(last("answer_local_api_ask")) === JSON.stringify({ id: 2, option: "no", text: null }), "点选项把选项 id 交回去");

  await send([ask(3, { options: PICK, allowText: true, body: "CI 已经过了" }), ask(4)]);
  await until(() => !action("总是允许")?.disabled);
  check(document.querySelector("#fixture .agent-notice__count")?.textContent?.includes("还有 1 个"), "多个提问排队，卡片上写还有几个");
  await click(action("总是允许"));
  await until(() => option("合进 main"));
  check(callers().length === 1 && callers()[0].source === "mcp-claude-code" && callers()[0].cwd === "/work/fuyu", "总是允许按「客户端 + 目录」记下");
  check(cardText().includes("CI 已经过了") && option("开新分支"), "显示说明和给定的选项");
  const input = document.querySelector<HTMLInputElement>("#fixture .agent-question__other")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "   ");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  check(!action("发送"), "只输入空白时不出现「发送」按钮，防止误发空回复");
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "先别发");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await until(() => action("发送") && !action("发送")?.disabled);
  await click(action("发送"));
  await until(() => (last("answer_local_api_ask") as { id?: number } | undefined)?.id === 3);
  check(JSON.stringify(last("answer_local_api_ask")) === JSON.stringify({ id: 3, option: null, text: "先别发" }), "允许写回复时可以只发一句话");

  await until(() => cardText().includes("要发布第 4 版吗") && option("是"));
  check(option("是"), "同一个调用方总是允许后，下一个提问直接给选项");
  await until(() => !action("稍后")?.disabled);
  await click(action("稍后"));
  await until(() => (last("close_local_api_ask") as { id?: number } | undefined)?.id === 4);
  check(JSON.stringify(last("close_local_api_ask")) === JSON.stringify({ id: 4, declined: false }), "「稍后」按未作答关掉，不替用户选");
  await until(() => !card() && island.mode === "collapsed");
  check(!card() && island.mode === "collapsed", "最后一个提问处理完，岛收起");

  await send([ask(7, { options: PICK, allowText: true })]);
  await until(() => option("合进 main") && !option("合进 main")?.disabled);
  await click(option("合进 main"));
  await until(() => (last("answer_local_api_ask") as { id?: number } | undefined)?.id === 7);
  check(JSON.stringify(last("answer_local_api_ask")) === JSON.stringify({ id: 7, option: "main", text: null }), "点击自定义选项会把对应选项 id 交回去");

  await send([ask(8, { options: PICK, allowText: true })]);
  await until(() => document.querySelector<HTMLInputElement>("#fixture .agent-question__other"));
  const enterInput = document.querySelector<HTMLInputElement>("#fixture .agent-question__other")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(enterInput, "回车直接发");
    enterInput.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await until(() => action("发送") && !action("发送")?.disabled);
  await act(async () => {
    enterInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", keyCode: 229, bubbles: true, cancelable: true }));
  });
  check((last("answer_local_api_ask") as { id?: number } | undefined)?.id === 7 && enterInput.value === "回车直接发", "用输入法按回车上屏时，不把半截内容当回答交出去");
  await act(async () => {
    enterInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  });
  await until(() => (last("answer_local_api_ask") as { id?: number } | undefined)?.id === 8);
  check(JSON.stringify(last("answer_local_api_ask")) === JSON.stringify({ id: 8, option: null, text: "回车直接发" }), "在自由回复框按回车可直接发送回复");

  await send([ask(9, { cwd: "/work/other" })]);
  await until(() => action("拒绝") && !action("拒绝")?.disabled);
  check(Boolean(action("允许这一次")) && !option("是") && cardText().includes("other"), "同一个客户端换了不同目录后仍先问是否允许，不越权复用旧目录授权");
  await click(action("拒绝"));
  await until(() => (last("close_local_api_ask") as { id?: number } | undefined)?.id === 9 && !card());
  check(JSON.stringify(last("close_local_api_ask")) === JSON.stringify({ id: 9, declined: true }), "不同目录的提问可独立拒绝且不影响已授权目录");

  await send([ask(5)]);
  await until(() => option("是"));
  await send([]);
  await until(() => !card());
  check(!card(), "接口那边超时（列表里没了）时卡片撤掉");

  const revoke = buttonIn("#settings .settings-button", "撤销");
  check(document.querySelector("#settings")?.textContent?.includes("/work/fuyu") && revoke, "设置里列出总是允许的调用方和目录");
  await click(revoke);
  await until(() => callers().length === 0);
  check(callers().length === 0 && !document.querySelector("#settings .settings-button"), "撤销后不再记住，列表消失");
  await send([ask(6)]);
  await until(() => action("允许这一次") && !action("允许这一次")?.disabled);
  check(action("允许这一次") && !option("是"), "撤销后下一个提问重新先问是否允许");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
