import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { useAgentAlerts, type AlertedNotice, type AlertedSession, type NoticeDwell, type RecentNotice } from "../../../src/desktop/ui/features/agent-status/useAgentAlerts";
import { DEFAULT_AGENT_NOTICE_OPTIONS } from "../../../src/desktop/ui/features/agent-status/notice/noticeOptions";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentAlertStarted } from "../../../src/desktop/ui/features/agent-status/agentSettings";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const DURATION_MS = 300;
const SUMMARY = "修好了，已合入 main。完成提醒现在显示最后的回复，Markdown 符号已经去掉，卡片最多三行，高度按内容。";
let inFront: string[] = [];
let focused: string[] = [];
mockIPC((command, args) => {
  if (command === "agent_sessions_in_front") return inFront;
  if (command === "focus_agent_window") {
    focused = [...focused, String((args as { sessionId?: string }).sessionId)];
    return true;
  }
  return null;
});
let hovering = false;
const looked = new Set<string>();
const TIMED: NoticeDwell = { completedMs: DURATION_MS, yourTurnMs: DURATION_MS, failedMs: DURATION_MS, hoverHold: true };

const session = (sessionId: string, phase: AgentSessionSummary["phase"], extra: Partial<AgentSessionSummary> = {}): AgentSessionSummary => ({
  provider: "claudeCode", sessionId, cwd: null, title: sessionId, model: null, effort: null,
  phase, lastMessage: null, updatedAt: 0, host: null, turnStartedAt: null, ...extra,
});

type Island = { mode: "collapsed" | "expanded"; page: string };
let island: Island = { mode: "collapsed", page: "todo" };
let alerted: AlertedSession | null = null;
let stack: readonly AlertedNotice[] = [];
let recent: readonly RecentNotice[] = [];
let recallRecent: (entry: RecentNotice) => void;
let setSessions: (sessions: AgentSessionSummary[]) => void;
let setIsland: (island: Island) => void;
let setCanAlert: (value: boolean) => void;
let setStarted: (value: AgentAlertStarted) => void;
let setRemindAfter: (ms: number) => void;
let setDwell: (dwell: NoticeDwell) => void;
let reminded: string[] = [];
let opens = 0;
let closes = 0;

function Harness() {
  const [sessions, changeSessions] = useState<AgentSessionSummary[]>([session("a", "running"), session("b", "running")]);
  const [state, changeIsland] = useState<Island>(island);
  const [canAlert, changeCanAlert] = useState(true);
  const [started, changeStarted] = useState<AgentAlertStarted>("off");
  const [remindAfterMs, changeRemindAfter] = useState(0);
  const [dwell, changeDwell] = useState(TIMED);
  setRemindAfter = changeRemindAfter;
  setDwell = changeDwell;
  setStarted = changeStarted;
  setSessions = changeSessions;
  setIsland = changeIsland;
  setCanAlert = changeCanAlert;
  island = state;
  ({ alerted, stack, recent, recallRecent } = useAgentAlerts({
    sessions,
    kinds: { started, completed: true, failed: true, waiting: true },
    dwell,
    recentLimit: 5,
    canAlert,
    isOpenOnAgents: state.mode === "expanded" && state.page === "agents",
    isCollapsed: state.mode === "collapsed",
    onOpen: () => { opens += 1; changeIsland({ mode: "expanded", page: "agents" }); },
    onClose: () => { closes += 1; changeIsland((current) => ({ ...current, mode: "collapsed" })); },
    remindAfterMs,
    onRemind: (sessions) => { reminded = [...reminded, ...sessions.map((one) => one.sessionId)]; },
    looked: (one) => looked.has(one.sessionId),
    isHovered: () => hovering,
  }));
  return null;
}

const latestAlert = (): AlertedSession | null => alerted;
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const results = document.getElementById("results")!;

try {
  await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Harness /></StrictMode>); });
  await wait(50);
  check(island.mode === "collapsed", "打开时已有的会话不弹");

  await act(async () => setSessions([session("a", "completed"), session("b", "running")]));
  await until(() => island.mode === "expanded" && island.page === "agents" && latestAlert()?.key === "claudeCode:a");
  const opened = latestAlert();
  check(island.mode === "expanded" && island.page === "agents" && opened?.key === "claudeCode:a" && opened.kind === "completed", "会话完成时打开 Agent 页，并指向这个会话");
  await until(() => island.mode === "collapsed");
  check(island.mode === "collapsed", "停留时间到了自动收起");

  inFront = ["b"];
  await act(async () => setSessions([session("a", "completed"), session("b", "waiting")]));
  await wait(50);
  check(island.mode === "collapsed", "会话窗口已在前台时不弹");
  inFront = ["a", "b"];
  await act(async () => setSessions([session("a", "completed"), session("b", "completed")]));
  await until(() => island.mode === "expanded" && latestAlert()?.key === "claudeCode:b");
  check(island.mode === "expanded" && latestAlert()?.key === "claudeCode:b", "前台的终端里不止一个会话时，分不清在看哪个，照常弹出");
  await until(() => island.mode === "collapsed");
  inFront = [];

  await act(async () => setSessions([session("a", "running"), session("b", "running")]));
  await act(async () => setCanAlert(false));
  await act(async () => setSessions([session("a", "failed"), session("b", "running")]));
  await wait(50);
  check(island.mode === "collapsed", "游戏模式勿扰时不弹");
  await act(async () => setCanAlert(true));

  await act(async () => setIsland({ mode: "expanded", page: "todo" }));
  await act(async () => setSessions([session("a", "failed"), session("b", "waiting")]));
  await wait(DURATION_MS + 100);
  check(island.mode === "expanded" && island.page === "todo", "你正在用展开的岛屿时不弹，也不替你收起");
  await act(async () => setIsland({ mode: "collapsed", page: "todo" }));

  await act(async () => setSessions([session("a", "running"), session("b", "running")]));
  await act(async () => setSessions([session("a", "completed"), session("b", "running")]));
  await until(() => island.mode === "expanded");
  hovering = true;
  await wait(DURATION_MS + 300);
  check(island.mode === "expanded", "鼠标停在岛上时倒计时停住，不收起");
  hovering = false;
  await wait(1500);
  check(island.mode === "expanded", "鼠标离开后至少再留 2 秒");
  await until(() => island.mode === "collapsed", 3000);
  check(island.mode === "collapsed", "鼠标离开 2 秒后收起");

  await act(async () => setSessions([session("a", "running"), session("b", "running")]));
  await act(async () => setSessions([session("a", "completed"), session("b", "running")]));
  await until(() => island.mode === "expanded");
  const press = (target: EventTarget) => act(async () => { target.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })); });
  await press(document.getElementById("row")!);
  await wait(DURATION_MS + 100);
  check(island.mode === "expanded", "在弹出的面板里点过以后不再自动收起");
  check(latestAlert()?.key === "claudeCode:a", "点的是这个会话那一行时，仍只显示这一个会话");
  await press(window);
  check(island.mode === "expanded" && latestAlert() === null, "点了岛上别处（如 Agent 按钮）就换回完整列表，岛屿不收起");
  await act(async () => setIsland({ mode: "collapsed", page: "agents" }));

  await act(async () => setSessions([session("a", "running"), session("b", "running")]));
  await act(async () => setSessions([session("a", "running"), session("b", "failed")]));
  await until(() => latestAlert()?.key === "claudeCode:b");
  check(latestAlert()?.key === "claudeCode:b", "下一条提醒只显示它自己的会话");
  await act(async () => setIsland({ mode: "expanded", page: "todo" }));
  check(latestAlert() === null, "切到别的页后不再是单会话视图");
  await act(async () => setIsland({ mode: "collapsed", page: "todo" }));
  await act(async () => setSessions([session("a", "running"), session("b", "running")]));
  await act(async () => setSessions([session("a", "completed"), session("b", "running")]));
  await until(() => island.mode === "collapsed" && latestAlert() === null);
  check(island.mode === "collapsed" && latestAlert() === null, "提醒自动收起后，下次打开 Agent 页是完整列表");

  await act(async () => setStarted("everyTurn"));
  await act(async () => setSessions([session("a", "running"), session("b", "running")]));
  await until(() => island.mode === "expanded" && latestAlert()?.key === "claudeCode:a");
  check(island.mode === "expanded" && latestAlert()?.key === "claudeCode:a" && latestAlert()?.kind === "started", "会话开始新一轮时弹出，只显示这个会话");
  await until(() => island.mode === "collapsed");
  await act(async () => setSessions([session("a", "completed"), session("b", "running")]));
  await until(() => island.mode === "collapsed" && latestAlert() === null);
  await act(async () => setStarted("newSession"));
  await act(async () => setSessions([session("a", "running"), session("b", "running")]));
  await wait(50);
  check(island.mode === "collapsed", "设为只在新会话时，已有会话的新一轮不弹");
  await act(async () => setSessions([session("a", "running"), session("b", "running"), session("n", "running")]));
  await until(() => island.mode === "expanded" && latestAlert()?.key === "claudeCode:n");
  check(island.mode === "expanded" && latestAlert()?.key === "claudeCode:n" && latestAlert()?.kind === "started", "新会话开始时弹出");
  await until(() => island.mode === "collapsed");

  const REMIND_MS = 800;
  const settle = async (ms: number) => { for (let waited = 0; waited < ms; waited += 25) await wait(25); };
  const waitFor = (sessions: AgentSessionSummary[]) => act(async () => setSessions(sessions));
  const done = [session("a", "completed"), session("b", "completed")];
  await act(async () => setStarted("off"));
  await waitFor(done);
  await wait(50);
  await act(async () => setRemindAfter(REMIND_MS));
  await waitFor([...done, session("w", "running")]);
  await wait(50);
  let opensBefore = opens;
  await waitFor([...done, session("w", "waiting")]);
  await wait(50);
  check(island.mode === "expanded" && latestAlert()?.key === "claudeCode:w" && opens === opensBefore + 1 && reminded.length === 0, "开始等你确认时先弹一次，这时还不算补提醒");
  await settle(DURATION_MS + 100);
  check(island.mode === "expanded" && latestAlert()?.key === "claudeCode:w", "等你确认不按停留时间收起，留到处理");
  await act(async () => setIsland({ mode: "collapsed", page: "agents" }));
  check(latestAlert() === null, "你自己收起岛后不再记着这条");
  opensBefore = opens;
  await settle(REMIND_MS + 400);
  check(reminded.join() === "w" && opens === opensBefore + 1, `过了设定时间还在等，再弹一次并通知补提醒（放提示音）（${reminded.join()}，弹出 ${opens - opensBefore} 次）`);
  await settle(REMIND_MS + DURATION_MS + 400);
  check(island.mode === "expanded" && reminded.length === 1 && opens === opensBefore + 1, `同一次等待只补提醒一次（${island.mode}，${reminded.join()}，弹出 ${opens - opensBefore}，收起 ${closes}，${latestAlert()?.kind}）`);
  await waitFor([...done, session("w", "running")]);
  await until(() => island.mode === "collapsed" && latestAlert() === null);
  check(island.mode === "collapsed" && latestAlert() === null, "处理完（不再等你确认）就收起");
  await waitFor([...done, session("w", "waiting")]);
  await settle(REMIND_MS + DURATION_MS + 600);
  check(reminded.join() === "w,w", `回答后再次等待，又会补提醒一次（${reminded.join()}）`);
  inFront = ["w"];
  await waitFor([...done, session("w", "running")]);
  await wait(50);
  await waitFor([...done, session("w", "waiting")]);
  await settle(REMIND_MS + DURATION_MS + 600);
  check(reminded.length === 2 && island.mode === "collapsed", `会话窗口在前台时不补提醒（${reminded.join()}，${island.mode}）`);
  inFront = [];
  await act(async () => setRemindAfter(0));
  await settle(DURATION_MS + 100);

  const ids = () => stack.map((one) => one.session.sessionId).join();
  await act(async () => setDwell({ ...TIMED, yourTurnMs: 0, failedMs: 0 }));
  await waitFor([session("a", "running"), session("b", "running"), session("c", "running"), session("d", "running")]);
  await wait(50);
  await waitFor([session("a", "completed"), session("b", "failed"), session("c", "completed", { replyMarker: "yourTurn" }), session("d", "waiting")]);
  await until(() => stack.length === 4);
  check(ids() === "d,b,c,a" && latestAlert()?.key === "claudeCode:d", `同时来几条时按紧急程度排：等你确认、出错、等你回复、完成，第一条就是显示的那条（${ids()}）`);
  await settle(DURATION_MS + 300);
  check(ids() === "d,b,c", `完成按停留时间走掉，等你回复、出错默认留着（${ids()}）`);
  await waitFor([session("a", "completed"), session("b", "failed"), session("c", "completed", { replyMarker: "yourTurn" }), session("d", "running")]);
  await until(() => latestAlert()?.key === "claudeCode:b");
  check(ids() === "b,c", `等你确认处理掉以后，下一条顶上来（${ids()}）`);
  looked.add("b");
  await until(() => latestAlert()?.key === "claudeCode:c");
  check(ids() === "c", "出错留到看过：切到那个窗口后走掉");
  hovering = true;
  await wait(DURATION_MS);
  hovering = false;
  await wait(1000);
  check(island.mode === "expanded" && ids() === "c", "等你回复留到看过：悬停过，移开后还留一会");
  await until(() => island.mode === "collapsed", 3000);
  check(island.mode === "collapsed" && ids() === "", "悬停过的那条移开 2 秒后走掉，全走完就收起");

  await act(async () => setDwell({ ...TIMED, hoverHold: false }));
  await waitFor([session("a", "running")]);
  await waitFor([session("a", "completed")]);
  await until(() => island.mode === "expanded");
  hovering = true;
  await until(() => island.mode === "collapsed");
  check(island.mode === "collapsed", "关掉悬停暂停后，鼠标停在上面也按时收起");
  hovering = false;

  await act(async () => setDwell(TIMED));
  await waitFor([session("a", "running")]);
  await waitFor([session("a", "completed")]);
  await until(() => island.mode === "expanded");
  await act(async () => latestAlert()?.openAgentPage?.());
  await wait(DURATION_MS + 300);
  check(island.mode === "expanded" && island.page === "agents" && latestAlert() === null && stack.length === 0, "打开 Agent 页：结束弹出，留在完整列表，不再自动收起");
  check(recent.length > 0 && recent[0].key === "claudeCode:a", "收起或切回列表后，刚刚的通知进回看条");
  const recalledEntry = recent[0];
  await act(async () => recallRecent(recalledEntry));
  check(latestAlert()?.key === recalledEntry.key && !recent.some((entry) => entry.key === recalledEntry.key), "点回看通知展开后，该通知立即从回看条移除");
  await act(async () => latestAlert()?.openAgentPage?.());
  check(latestAlert() === null && !recent.some((entry) => entry.key === recalledEntry.key), "回看通知点返回后不会重新回到回看条");
  await act(async () => setIsland({ mode: "collapsed", page: "agents" }));

  const panel = createRoot(document.getElementById("panel")!);
  const listed = [session("a", "completed"), session("b", "running"), { ...session("c", "completed"), lastMessage: SUMMARY }];
  let measured = 0;
  const card = (id: string, alerted: AgentSessionSummary): AlertedSession => ({
    key: `claudeCode:${id}`, kind: "completed", session: alerted, rowHeight: 78, measure: (height) => { measured = height; },
  });
  const rows = () => [...document.querySelectorAll("#panel .agent-sessions__list > li:not(.agent-focused__section)")].map((row) => (row as HTMLElement).dataset.sessionKey);
  await act(async () => panel.render(<AgentSessionsPanel sessions={listed} hostDisplay="off" showUsage />));
  check(rows().length === 3, "平时 Agent 页列出全部会话");
  await act(async () => panel.render(<AgentSessionsPanel sessions={listed} hostDisplay="off" showUsage reveal={card("c", listed[2])} />));
  check(rows().join() === "claudeCode:c" && !document.querySelector("#panel .agent-usage"), "弹出提醒时只显示触发的那一个会话，不显示用量");
  const reply = document.querySelector<HTMLElement>("#panel .agent-notice-message__text");
  check(reply?.textContent === SUMMARY && reply.parentElement?.style.getPropertyValue("--notice-lines") === "6", "完成的会话在通知卡上显示最后的回复，默认最多 6 行");
  const row = document.querySelector<HTMLElement>("#panel .agent-sessions__list > li")!;
  check(measured > 36 && measured === row.offsetHeight, `卡片把这一行的实际高度交给岛屿（${measured}px）`);
  await act(async () => panel.render(<AgentSessionsPanel sessions={listed} hostDisplay="off" />));
  check(!document.querySelector("#panel .agent-session--completed .agent-session__message"), "平时 Agent 页里结束的会话仍折叠成一行");
  let pageOpens = 0;
  const toPage = () => { pageOpens += 1; };
  const click = (selector: string) => act(async () => { document.querySelector<HTMLElement>(`#panel ${selector}`)?.click(); });
  focused = [];
  await act(async () => panel.render(<AgentSessionsPanel sessions={listed} hostDisplay="off" reveal={card("c", listed[2])} onOpenAgentPage={toPage} />));
  await click(".agent-notice__title");
  check(focused.join() === "c" && pageOpens === 0, "默认点通知本体切到会话所在的窗口");
  await click(".agent-notice__corner");
  check(pageOpens === 1, "右上角 ↗ 打开 Agent 页");
  await act(async () => panel.render(<AgentSessionsPanel sessions={listed} hostDisplay="off" reveal={card("c", listed[2])} onOpenAgentPage={toPage} notice={{ ...DEFAULT_AGENT_NOTICE_OPTIONS, click: "page" }} />));
  await click(".agent-notice__title");
  check(pageOpens === 2 && focused.join() === "c", "设成打开 Agent 页后，点本体打开 Agent 页");
  await click(".agent-notice__corner");
  check(focused.join() === "c,c", "这时右上角换成切到会话窗口");
  const gone = session("d", "completed");
  await act(async () => panel.render(<AgentSessionsPanel sessions={listed} hostDisplay="off" reveal={card("d", gone)} />));
  check(rows().join() === "claudeCode:d", "列表里没有这个会话（只列运行中的）时，按提醒时的样子显示它");

  const grouped = [...listed, session("w", "waiting")];
  const keysInList = () => [...document.querySelectorAll<HTMLElement>("#panel .agent-sessions__list > li")].map((item) => item.dataset.sessionKey).join();
  const unseenA = { keys: new Set(["claudeCode:a"]), markSeen: () => undefined };
  await act(async () => panel.render(<AgentSessionsPanel sessions={grouped} hostDisplay="off" view="focused" group="status" unseen={unseenA} />));
  check(keysInList() === "section:need,claudeCode:w,section:run,claudeCode:b,section:review,claudeCode:a,section:done,claudeCode:c", `按状态分组时分成等你、运行中、待审阅、完成四段（${keysInList()}）`);
  check(document.querySelector("#panel [data-session-key='section:need']")?.textContent === "等你 · 1", "每段标题写着这一段有几个会话");
  await act(async () => panel.render(<AgentSessionsPanel sessions={grouped.map((one) => (one.sessionId === "b" ? { ...one, phase: "waiting" } : one))} hostDisplay="off" view="focused" group="status" unseen={unseenA} />));
  const needPart = keysInList().split(",section:review")[0].split(",").sort().join();
  check(needPart === "claudeCode:b,claudeCode:w,section:need" && !keysInList().includes("section:run"), `会话要你处理时从运行中挪到等你（${keysInList()}）`);
  await act(async () => panel.render(<AgentSessionsPanel sessions={grouped} hostDisplay="off" view="focused" group="computer" unseen={unseenA} />));
  check(!document.querySelector("#panel [data-session-key='section:need']"), "不按状态分组时没有这几段");
  await act(async () => panel.render(<AgentSessionsPanel sessions={listed} hostDisplay="off" reveal={card("d", gone)} />));

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
