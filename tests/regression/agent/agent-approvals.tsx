import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import type { AgentApprovalRequest } from "../../../src/desktop/ui/features/agent-status/approvals/api";
import { HAND_BACK_GRACE_MS, useAgentApprovals, type AgentApprovals } from "../../../src/desktop/ui/features/agent-status/approvals/useAgentApprovals";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import { DEFAULT_AGENT_NOTICE_OPTIONS } from "../../../src/desktop/ui/features/agent-status/notice/noticeOptions";
import { until } from "../shared/pollUntil";
import "../../../src/desktop/ui/styles/tokens.css";
import { checkAlwaysAllow } from "./alwaysAllowChecks";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const copied: string[] = [];
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (value: string) => { copied.push(value); } } });

const COMMAND = "pnpm test:regression agent && git status --short && cmd //c echo 一条很长的命令，用来看两行之后是否折叠，点开后能看到全部内容";
const names: string[] = [];
const idOf = (name: string) => (names.includes(name) ? names.indexOf(name) : names.push(name) - 1) + 1;
const nameOf = (id: unknown) => names[Number(id) - 1] ?? String(id);
const request = (name: string, sessionId: string, extra: Partial<AgentApprovalRequest> = {}): AgentApprovalRequest => ({
  id: idOf(name), kind: "permission", agent: "claudeCode", sessionId, permissionSuggestions: null, cwd: "E:\\Projects\\fuyu", toolName: "Bash",
  toolInput: { command: COMMAND, description: "跑回归页并查看改动" }, receivedAt: 0, ...extra,
});
const SUGGESTIONS = [{ type: "addRules", rules: [{ toolName: "Bash", ruleContent: "pnpm test:regression:*" }], behavior: "allow", destination: "localSettings" }];

let pending: AgentApprovalRequest[] = [request("p1", "s1", { permissionSuggestions: SUGGESTIONS })];
let inFront: string[] = [];
const decisions: string[] = [];
const revokedGrants: string[] = [];
const focused: string[] = [];
let hotkeys: string[] = [];
let endpointEnabled = false;
let answered: Record<string, string> | null = null;
let sentMessage: string | null = null;
mockIPC(
  (command, args) => {
    const payload = args as Record<string, unknown>;
    if (command === "agent_sessions_in_front") return inFront;
    if (command === "agent_approval_pending") return pending;
    if (command === "agent_approval_decide") {
      decisions.push(`${nameOf(payload.id)}:${String(payload.decision)}`);
      answered = (payload.answers as Record<string, string> | null) ?? null;
      sentMessage = (payload.message as string | null) ?? null;
    }
    if (command === "focus_agent_window") focused.push(String(payload.sessionId));
    if (command === "set_agent_approval_enabled") endpointEnabled = Boolean(payload.enabled);
    if (command === "set_agent_approval_hotkeys") hotkeys = (payload.hotkeys as { shortcut: string }[]).map((item) => item.shortcut);
    if (command === "set_plugin_approval_grant") {
      revokedGrants.push(`${String(payload.pluginId)}:${String(payload.level)}`);
      return null;
    }
    return command === "focus_agent_window" ? true : null;
  },
  { shouldMockEvents: true },
);

const sessions: AgentSessionSummary[] = [{
  provider: "claudeCode", sessionId: "s1", cwd: "E:\\Projects\\fuyu", title: "岛上审批", model: null, effort: null,
  phase: "waiting", lastMessage: null, updatedAt: 0, host: null, turnStartedAt: null,
}, {
  provider: "claudeCode", sessionId: "s-app", cwd: "E:\\Projects\\fuyu", title: "桌面 App 里的会话", model: null, effort: null,
  phase: "waiting", lastMessage: null, updatedAt: 0, host: { name: "Claude", exe: null, kind: "app" }, turnStartedAt: null,
}];

type Island = { mode: "collapsed" | "expanded"; page: string };
let island: Island = { mode: "collapsed", page: "todo" };
let approvals: AgentApprovals | null = null;
let setIsland: (island: Island) => void;
let setEnabled: (value: boolean) => void;
let setWhenInFront: (value: boolean) => void;

function Harness() {
  const [state, changeIsland] = useState<Island>(island);
  const [enabled, changeEnabled] = useState(true);
  const [whenInFront, changeWhenInFront] = useState(false);
  setIsland = changeIsland;
  setEnabled = changeEnabled;
  setWhenInFront = changeWhenInFront;
  island = state;
  const isOpenOnAgents = state.mode === "expanded" && state.page === "agents";
  approvals = useAgentApprovals({
    enabled,
    whenInFront,
    isOpenOnAgents,
    onOpen: () => changeIsland({ mode: "expanded", page: "agents" }),
    onClose: () => changeIsland((current) => ({ ...current, mode: "collapsed" })),
  });
  return isOpenOnAgents ? <AgentSessionsPanel sessions={sessions} hostDisplay="off" approvals={approvals} notice={{ ...DEFAULT_AGENT_NOTICE_OPTIONS, commandLines: 1 }} /> : null;
}

const last = (items: string[]) => items[items.length - 1];
const current = () => (approvals?.current ? nameOf(approvals.current.id) : null);
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const send = (item: AgentApprovalRequest) => act(async () => { await emit("agent-approval-requested", item); });
const close = (name: string, reason: string) => act(async () => { await emit("agent-approval-closed", { id: idOf(name), reason }); });
const button = (name: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("#fixture .agent-notice__button")].find((item) => item.querySelector(".agent-notice__label")?.textContent === name);
const click = (target: HTMLElement | undefined) => act(async () => { target?.click(); });
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const results = document.getElementById("results")!;

try {
  await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Harness /></StrictMode>); });
  await until(() => island.mode === "expanded" && island.page === "agents" && current() === "p1");
  check(island.mode === "expanded" && island.page === "agents" && current() === "p1", "打开岛屿时已在等待的请求会弹出 Agent 页");
  check(endpointEnabled, "岛上审批开着时通知端点挂起请求");
  pending = [];
  const preview = document.querySelector<HTMLElement>("#fixture .agent-approval__preview")!;
  check(preview.textContent === COMMAND && getComputedStyle(preview).getPropertyValue("-webkit-line-clamp") === "2", "卡片显示完整命令，命令行数设成 1 时审批卡折成两行");
  check(document.querySelector("#fixture .agent-notice__title")?.textContent?.includes("岛上审批"), "卡片用会话列表里的标题");
  check(document.querySelector("#fixture .agent-approval__note")?.textContent === "跑回归页并查看改动", "显示 Agent 对命令的说明");
  check(button("始终允许")?.title.includes("Bash(pnpm test:regression:*)"), "有建议规则时显示「始终允许」，提示里写出规则");
  const collapsedHeight = approvals!.cardHeight;
  await click(preview);
  await until(() => approvals!.cardHeight > collapsedHeight);
  check(approvals!.cardHeight > collapsedHeight, `点开命令后卡片变高，岛屿跟着变（${collapsedHeight} → ${approvals!.cardHeight}px）`);

  check(button("允许")?.disabled, "卡片出现后 0.5 秒内按钮不可点");
  await until(() => !button("允许")?.disabled);
  await click(button("允许"));
  await until(() => decisions.join() === "p1:allow" && current() === null);
  check(decisions.join() === "p1:allow" && current() === null, "点「允许」把决定发回 Agent");
  check(island.mode === "collapsed", "最后一个请求处理完，由它打开的岛屿收起");

  await checkAlwaysAllow({
    current, button, click, until, check, decided: () => last(decisions),
    send: (name, permissionSuggestions) => send(request(name, "s1", { permissionSuggestions })),
  });

  await send(request("q1", "s1"));
  await send(request("q2", "s2", { agent: "codex", permissionSuggestions: SUGGESTIONS, toolInput: { command: ["git", "push"] } }));
  await until(() => current() === "q1" && Boolean(document.querySelector("#fixture .agent-notice__count")?.textContent?.includes("还有 1 个")));
  check(current() === "q1" && document.querySelector("#fixture .agent-notice__count")?.textContent?.includes("还有 1 个"), "多个请求排队，卡片上显示还有几个");
  check(!button("始终允许"), "没有建议规则时不显示「始终允许」");
  await until(() => !button("拒绝")?.disabled);
  await click(button("拒绝"));
  await until(() => last(decisions) === "q1:deny" && current() === "q2");
  check(last(decisions) === "q1:deny" && current() === "q2", "拒绝后显示下一个");
  check(document.querySelector("#fixture .agent-approval__preview")?.textContent === "git push", "Codex 的参数列表拼成一行命令");
  check(!button("始终允许"), "Claude Code 以外的代理不显示「始终允许」");
  check(button("允许")?.disabled, "换成下一个请求时按钮重新等 0.5 秒");
  await close("q2", "disconnected");
  await until(() => current() === null && island.mode === "collapsed");
  check(current() === null && island.mode === "collapsed", "Agent 那边断开（按了 Esc）时撤掉卡片");

  await send(request("e1", "s1"));
  await send(request("e2", "s2"));
  await until(() => current() === "e1");
  await close("e1", "answeredElsewhere");
  await until(() => current() === "e2");
  check(current() === "e2" && !decisions.some((decision) => decision.startsWith("e1:")), "终端里已经答了的请求撤掉卡片，不再发决定，下一个顶上");
  await close("e2", "answeredElsewhere");
  await until(() => current() === null && island.mode === "collapsed");
  check(current() === null && island.mode === "collapsed", "全在终端答完后，由卡片打开的岛屿收起");

  const EDIT = { file_path: "E:\\Projects\\fuyu\\src\\main.tsx", old_string: "keep\nold\n", new_string: "keep\nnew 1\nnew 2\n" };
  await send(request("d1", "s1", { toolName: "Edit", toolInput: EDIT }));
  await until(() => current() === "d1" && Boolean(document.querySelector("#fixture .agent-approval__edit-head")));
  check(document.querySelector("#fixture .agent-approval__edit-head")?.textContent === "main.tsx+2−1", "编辑请求显示文件名和增删行数");
  check(!document.querySelector("#fixture .agent-approval__diff"), "收起时不显示 diff");
  await click(document.querySelector<HTMLElement>("#fixture .agent-approval__preview")!);
  const diffLines = () => [...document.querySelectorAll("#fixture .agent-approval__diff-line")].map((line) => line.textContent).join("|");
  await until(() => diffLines() === "- old|+ new 1|+ new 2");
  check(diffLines() === "- old|+ new 1|+ new 2", "点开后显示 diff 摘要，只列改了的行");
  await click(document.querySelector<HTMLElement>("#fixture .agent-approval__copy")!);
  await until(() => copied.length === 1);
  check(copied[0] === "-old\n+new 1\n+new 2" && document.querySelector("#fixture .agent-approval__copy")?.getAttribute("aria-label") === "已复制", "复制按钮复制整段 diff，并提示已复制");
  await close("d1", "disconnected");
  await until(() => current() === null && island.mode === "collapsed");

  const PLAN = { plan: "# 计划\n\n1. 先改审批卡\n2. 再补回归页", planFilePath: "/tmp/plan.md" };
  const plan = (name: string) => send(request(name, "s1", { toolName: "ExitPlanMode", toolInput: PLAN }));
  await plan("m1");
  await until(() => current() === "m1" && Boolean(document.querySelector("#fixture .agent-plan")));
  check(document.querySelector("#fixture .agent-plan .agent-notice-message h3")?.textContent === "计划" && !document.querySelector("#fixture .agent-approval__preview"), "ExitPlanMode 弹计划卡，按 Markdown 显示计划，不是普通审批卡");
  check(["退回", "批准并自动编辑", "批准", "到终端"].every((name) => button(name)), "计划卡有批准、批准并自动编辑、退回和到终端");
  await until(() => !button("批准并自动编辑")?.disabled);
  await click(button("批准并自动编辑"));
  await until(() => last(decisions) === "m1:acceptEdits" && current() === null);
  check(last(decisions) === "m1:acceptEdits", "「批准并自动编辑」发回 acceptEdits");

  await plan("m2");
  await until(() => current() === "m2" && !button("退回")?.disabled);
  await click(button("退回"));
  const box = () => document.querySelector<HTMLTextAreaElement>("#fixture .agent-plan__feedback");
  await until(() => box());
  check(box() && button("发送反馈") && !button("批准"), "点「退回」出现反馈框，按钮换成取消和发送反馈");
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(box(), "先别动数据库");
    box()!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const planLimit = () => getComputedStyle(document.querySelector("#fixture .agent-plan .agent-notice-message__text")!).maxHeight;
  await act(async () => box()!.focus());
  const focusedLimit = planLimit();
  await act(async () => box()!.blur());
  check(focusedLimit === planLimit(), "反馈框失焦时计划卡不变矮，按下「发送反馈」时按钮不会挪走");
  await click(button("发送反馈"));
  await until(() => last(decisions) === "m2:deny" && current() === null);
  check(last(decisions) === "m2:deny" && sentMessage === "先别动数据库", "发送反馈时拒绝并把反馈原样带回去");

  await plan("m3");
  await until(() => current() === "m3" && !button("批准")?.disabled);
  await click(button("批准"));
  await until(() => last(decisions) === "m3:allow" && current() === null);
  check(last(decisions) === "m3:allow", "「批准」发回 allow");
  await until(() => island.mode === "collapsed");

  await send(request("t1", "s1"));
  await until(() => !button("到终端")?.disabled);
  await click(button("到终端"));
  await until(() => last(decisions) === "t1:terminal" && last(focused) === "s1");
  check(last(decisions) === "t1:terminal" && last(focused) === "s1", "「到终端」交回终端并切到它的窗口");

  check(hotkeys.length === 0, "卡片消失后释放快捷键");
  await send(request("k1", "s1"));
  await wait(100);
  check(hotkeys.length === 0, "卡片出现后 0.5 秒内不注册快捷键");
  await until(() => hotkeys.join() === "Ctrl+Alt+Y,Ctrl+Alt+N,Ctrl+Alt+E");
  check(hotkeys.join() === "Ctrl+Alt+Y,Ctrl+Alt+N,Ctrl+Alt+E", "卡片可以操作后注册快捷键");
  await act(async () => { await emit("agent-approval-hotkey", { action: "deny" }); });
  await until(() => last(decisions) === "k1:deny" && current() === null && hotkeys.length === 0);
  check(last(decisions) === "k1:deny" && current() === null && hotkeys.length === 0, "按快捷键和点按钮一样，处理完释放快捷键");

  inFront = ["s1"];
  await send(request("f1", "s1"));
  await until(() => last(decisions) === "f1:terminal");
  check(last(decisions) === "f1:terminal" && island.mode === "collapsed", "会话窗口已在前台时直接交回终端，不弹");
  await act(async () => setWhenInFront(true));
  await send(request("f2", "s1"));
  await until(() => current() === "f2" && island.page === "agents");
  check(current() === "f2" && island.page === "agents", "设置了「终端在前台时也弹出」时，前台会话的请求也弹卡片");
  await close("f2", "disconnected");
  await until(() => current() === null);
  await act(async () => setWhenInFront(false));
  inFront = [];

  await act(async () => setEnabled(false));
  await until(() => !endpointEnabled);
  check(!endpointEnabled, "勿扰或关掉岛上审批时，端点自己把请求交回终端");
  await send(request("g1", "s1"));
  await until(() => last(decisions) === "g1:terminal");
  check(last(decisions) === "g1:terminal" && island.mode === "collapsed", "游戏模式勿扰时直接交回终端");
  await act(async () => setEnabled(true));

  await act(async () => setIsland({ mode: "expanded", page: "todo" }));
  const input = document.getElementById("typing") as HTMLInputElement;
  input.focus();
  await send(request("w1", "s1"));
  await wait(200);
  check(island.page === "todo" && current() === "w1", "正在岛上打字时先不切页，请求排着");
  input.blur();
  await until(() => island.page === "agents");
  check(island.page === "agents", "打完字后切到 Agent 页显示卡片");
  await act(async () => setIsland({ mode: "expanded", page: "todo" }));
  await until(() => island.page === "todo" && current() === "w1");
  check(island.page === "todo" && current() === "w1", "你切走以后不再把你拉回来");
  await act(async () => setEnabled(false));
  await wait(500);
  await act(async () => setEnabled(true));
  await wait(HAND_BACK_GRACE_MS);
  check(current() === "w1" && last(decisions) !== "w1:terminal", "勿扰只闪一下时，卡片留着不交回终端");
  await act(async () => setEnabled(false));
  await wait(500);
  check(current() === "w1", "转入勿扰后先等一会儿再交回");
  await until(() => last(decisions) === "w1:terminal" && current() === null, HAND_BACK_GRACE_MS + 1000);
  check(last(decisions) === "w1:terminal" && current() === null, "转入勿扰时，还在等的请求交回终端");

  await act(async () => setEnabled(true));
  await act(async () => setIsland({ mode: "collapsed", page: "todo" }));
  const DRINK = "你更喜欢哪种饮品？";
  const EXTRAS = "要加什么？";
  const drink = { question: DRINK, header: "饮品", multiSelect: false, options: [{ label: "咖啡", description: "提神" }, { label: "茶", description: "" }] };
  const extras = { question: EXTRAS, header: "", multiSelect: true, options: [{ label: "糖", description: "" }, { label: "奶", description: "" }, { label: "冰", description: "" }] };
  const ask = (name: string, questions: unknown[]) =>
    send(request(name, "s1", { kind: "question", toolName: "AskUserQuestion", toolInput: { questions } }));
  const option = (label: string, nth = 0) => {
    const item = document.querySelectorAll("#fixture .agent-question__item")[nth];
    return [...(item?.querySelectorAll<HTMLButtonElement>(".agent-question__option") ?? [])].find((entry) => entry.querySelector(".agent-question__option-label")?.textContent === label);
  };
  const press = (key: string, target: EventTarget = window) =>
    act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });

  await ask("a1", [drink]);
  await until(() => island.page === "agents" && Boolean(document.querySelector("#fixture .agent-question")));
  check(island.page === "agents" && document.querySelector("#fixture .agent-question") && !document.querySelector("#fixture .agent-approval__preview"), "提问弹出提问卡片，不是审批卡片");
  check(document.querySelector("#fixture .agent-question__text")?.textContent === `饮品${DRINK}`, "卡片显示问题和标题");
  await until(() => hotkeys.join() === "Ctrl+Alt+E");
  check(hotkeys.join() === "Ctrl+Alt+E", "提问卡片只注册「到终端」的全局快捷键");
  check(option("咖啡")?.querySelector(".agent-question__option-desc")?.textContent === "提神" && document.querySelector("#fixture .agent-question__options--detailed"), "选项有说明时直接写在选项下面，不只放在悬停提示里");
  check([...document.querySelectorAll("#fixture .agent-question__key")].map((key) => key.textContent).join() === "A,B", "选项用 A、B 编号，和 Agent 自己的问答卡一致");
  await press("b");
  await until(() => last(decisions) === "a1:answer");
  check(last(decisions) === "a1:answer" && answered?.[DRINK] === "茶", "只有一个单选问题时，按字母键直接提交那个选项");

  await ask("a2", [drink, extras]);
  await until(() => !button("到终端")?.disabled);
  await click(option("咖啡"));
  const submitButton = () => button("提交");
  check(last(decisions) === "a1:answer" && submitButton()?.disabled, "有多个问题时选了不会马上提交，还有问题没答时「提交」不可点");
  await click(option("冰", 1));
  await click(option("糖", 1));
  await click(submitButton());
  await until(() => last(decisions) === "a2:answer");
  check(last(decisions) === "a2:answer" && answered?.[DRINK] === "咖啡" && answered?.[EXTRAS] === "糖, 冰", "多选按选项顺序用逗号连起来，和其他问题一起提交");

  await ask("a3", [drink]);
  await until(() => !button("到终端")?.disabled);
  const other = document.querySelector<HTMLInputElement>("#fixture .agent-question__other")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(other, "白开水就好");
    other.dispatchEvent(new Event("input", { bubbles: true }));
  });
  check(submitButton() && !submitButton()!.disabled, "填了其他回答后出现「提交」");
  await press("Enter", other);
  await until(() => last(decisions) === "a3:answer");
  check(last(decisions) === "a3:answer" && answered?.[DRINK] === "白开水就好", "在输入框按回车，把填的文字原样作为回答");

  await ask("a4", [drink]);
  await until(() => !button("到终端")?.disabled);
  await click(button("到终端"));
  await until(() => last(decisions) === "a4:terminal" && current() === null && island.mode === "collapsed");
  check(last(decisions) === "a4:terminal" && current() === null && island.mode === "collapsed", "提问也能交回终端，处理完岛屿收起");

  await send(request("a5", "s-app", { kind: "question", toolName: "AskUserQuestion", toolInput: { questions: [drink] } }));
  await until(() => !button("回到 Claude")?.disabled);
  check(button("回到 Claude") && !button("到终端"), "会话跑在桌面 App 里时，交回按钮写「回到 Claude」，不写「到终端」");
  await click(button("回到 Claude"));
  await until(() => last(decisions) === "a5:terminal" && current() === null && island.mode === "collapsed");

  await send(request("p-plugin", "s1"));
  await until(() => island.mode === "expanded" && current() === "p-plugin");
  await act(async () => {
    await emit("agent-approval-closed", {
      id: idOf("p-plugin"),
      reason: "decided",
      decision: "allow",
      decidedBy: { kind: "plugin", pluginId: "@ann/auto-guard", displayName: "自动守卫" },
    });
  });
  await until(() => Boolean(document.querySelector("#fixture [data-plugin-receipt='@ann/auto-guard']")));
  const receiptBadge = document.querySelector<HTMLElement>("#fixture [data-plugin-receipt='@ann/auto-guard']");
  check(
    receiptBadge?.dataset.pluginDecision === "allow"
      && receiptBadge.textContent?.includes("自动守卫")
      && Boolean(document.querySelector("#fixture .agent-approval__preview")),
    "正在查看的原卡被插件裁决时，回执卡覆盖原卡并标明插件名与命令预览",
  );
  await click(button("撤销授权"));
  await until(() => revokedGrants.includes("@ann/auto-guard:null") && island.mode === "collapsed");
  check(revokedGrants.includes("@ann/auto-guard:null") && island.mode === "collapsed", "回执卡点「撤销授权」立即撤销该插件权限并收起卡片");

  const fastReq = request("p-fast", "s1", { toolInput: { command: "echo fast-plugin" } });
  await act(async () => {
    await emit("agent-approval-closed", {
      id: fastReq.id,
      reason: "decided",
      decision: "deny",
      decidedBy: { kind: "plugin", pluginId: "@ann/fast-guard", displayName: "极速守卫" },
      request: fastReq,
    });
  });
  await until(() => Boolean(document.querySelector("#fixture [data-plugin-receipt='@ann/fast-guard']")));
  const fastBadge = document.querySelector<HTMLElement>("#fixture [data-plugin-receipt='@ann/fast-guard']");
  check(
    fastBadge?.dataset.pluginDecision === "deny"
      && fastBadge.textContent?.includes("极速守卫")
      && Boolean(document.querySelector("#fixture .agent-approval__preview")?.textContent?.includes("echo fast-plugin")),
    "插件在卡片打开前已完成裁决时，仍附带原命令预览弹出拒绝回执卡",
  );
  await click(button("知道了"));
  await until(() => current() === null && island.mode === "collapsed");
  check(current() === null && island.mode === "collapsed", "回执卡点「知道了」立即关闭并收起岛屿");

  const sessionReq = request("p-session", "s1", { toolInput: { command: "npm test" } });
  await act(async () => {
    await emit("agent-approval-closed", {
      id: sessionReq.id, reason: "decided", decision: "allowSession",
      decidedBy: { kind: "plugin", pluginId: "@fuyu/mobile-bridge", displayName: "手机远控" }, request: sessionReq,
    });
  });
  await until(() => Boolean(document.querySelector("#fixture [data-plugin-receipt='@fuyu/mobile-bridge']")));
  const sessionBadge = document.querySelector<HTMLElement>("#fixture [data-plugin-receipt='@fuyu/mobile-bridge']");
  check(sessionBadge?.dataset.pluginDecision === "allowSession" && sessionBadge.textContent?.includes("已允许（本会话）"), "按会话放行的插件裁决显示本会话回执标签");
  await click(button("知道了"));
  await until(() => current() === null && island.mode === "collapsed");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
