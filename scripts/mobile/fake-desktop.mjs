#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { parseArgs } from "node:util";
import { connectDesktopRelay, createIdentity, DesktopGateway, encodePairing, loadIdentity, toBase64Url, randomBytes } from "../../packages/mobile-client/src/index.mjs";
import { lanAddresses, startAnnouncer, startDirectServer } from "../../packages/mobile-client/src/node/index.mjs";
import { fakeWelcomePayload, runAwakeCommand } from "./fake-desktop/awake.mjs";
import { LIVE_MODES, runLiveCommand } from "./fake-desktop/liveActivity.mjs";
import { createRelayServer } from "../../packages/mobile-relay/src/relay.mjs";
import { APPROVAL_KINDS } from "./fake-desktop/approvals.mjs";
import { SCENARIOS } from "./fake-desktop/data.mjs";
import { addApproval, appendBlocks, appendMessage, createHandlers, createState, lastSeqOf, resetScenario, sessionsOf } from "./fake-desktop/handlers.mjs";
import { OUTPUT_MODES, runStream, STREAM_ENDINGS } from "./fake-desktop/live.mjs";
import { PLAN_ACTIONS, runPlan } from "./fake-desktop/plan.mjs";
import { bumpCommand, steerCommand, STOP_FAIL_CODES } from "./fake-desktop/steer.mjs";
import { REPLY_MODES } from "./fake-desktop/reply.mjs";
import { buildFakePushEvent, formatPushResults, PUSH_EVENT_KINDS } from "./fake-desktop/push.mjs";
import { NEW_SESSION_MODES, runNewSessionCommand } from "./fake-desktop/newSession.mjs";
import { SLASH_MODES } from "./fake-desktop/slashCommands.mjs";
import { quotaAlertForMode, USAGE_MODES } from "./fake-desktop/usage.mjs";

const HELP = `假电脑：给手机 App 走查和验收用。
启动  node scripts/mobile/fake-desktop.mjs [场景] [--port 47899] [--control 47898] [--relay-port 8787] [--lan] [--announce] [--state <文件>] [--name <电脑名>]
场景  ${SCENARIOS.join(" | ")}
命令  node scripts/mobile/fake-desktop.mjs ctl <命令> [参数]
  status                    看场景、连接和待批数
  pair [--sim <模拟器名>]     生成配对码（2 分钟内有效，带 --sim 直接放进模拟器剪贴板）
  pair-request <accept|reject|hang>  手机从“找到电脑”点连接时怎么回应
  scenario <场景>            换场景（手机会收到刷新事件）
  approve [种类]              来一条新审批（pair 是同一会话连着两条）
                            ${APPROVAL_KINDS.join(" | ")}
  last-answers              查看最近一次从手机收到的提问回答
  close-approval            电脑上处理掉最早一条
  append <sessionId> <文字>   往会话里追加一条回复
  output <${OUTPUT_MODES.join("|")}>   之后「看完整输出」拿到什么
  stream [sessionId] [${STREAM_ENDINGS.join("|")}]  边写边显示一条回复（默认 s-run，drop 是中途断线）
  plan [会话] [${PLAN_ACTIONS.join("|")}]  推进手机上的清单（plan 场景；默认 s-plan-desk；会话 s-plan-desk/far/todo/long）
  tool [sessionId] [秒]        挂一个正在跑的命令，到时出结果（默认 s-run、30 秒）
  reply <${REPLY_MODES.join("|")}> [错误码]  模拟各种回复能力与原因码
  steer <on|off> [ok|fail] [${STOP_FAIL_CODES.join("|")}]  代理在跑时能不能「现在插话」，以及「停下」成不成功和失败码（成功后那条会话变成完成）
  bump [会话]               让一条没有审批的会话更新并插到「需要你」最上面（默认 s-ask）
  slash <${SLASH_MODES.join("|")}>       切换斜杠命令清单（默认 Claude 有命令、其余代理为空）
  newsession <${NEW_SESSION_MODES.join("|")}>  切换手机新建会话授权与返回状态（默认 off）
  usage <${USAGE_MODES.join("|")}>  切换 AI 额度状态（warn 超过 80%、exhausted 用完、multi 多代理与余额、reasons 各种失败原因码、empty 隐藏空壳）
  push-state / push-log     查看推送开关、静音会话和投递拦截记录
  push-event <${PUSH_EVENT_KINDS.join("|")}> [sessionId] | push-burst [sessionId]  模拟推送事件与合并
  live <${LIVE_MODES.join("|")}> [category]  模拟锁屏实时进度四种状态或查看令牌
  lock <on|off> | awake <on|off>  模拟电脑锁屏/解锁、保持唤醒状态
  sent                      查看假电脑实际收到的回复记录（按顺序，含附件路径）
  attachments               查看假电脑收到的会话附件列表与落盘路径
  clip-grant <none|read|write|control>  切换剪贴板授权档位（read 可测只读隐藏按钮并拒绝写操作）
  clip-list                 查看当前假电脑的剪贴板历史（含收藏状态与发来的图片）
  history <on|off>           off 装成不能翻更早的老电脑（drop 一下生效）
  slow <毫秒>                每个请求都拖这么久，0 关掉
  fail <方法> [错误码] | off   指定方法报错
  drop | down | up           断开后立刻恢复 / 停掉 / 恢复直连口
  revoke                    把已配对的手机都移除`;

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    port: { type: "string", default: "47899" },
    control: { type: "string", default: "47898" },
    "relay-port": { type: "string" },
    lan: { type: "boolean", default: false },
    announce: { type: "boolean", default: false },
    state: { type: "string", default: join(homedir(), ".fuyu-dispatch", "fake-desktop", "state.json") },
    sim: { type: "string" },
    name: { type: "string", default: "假电脑 Fake Mac" },
    help: { type: "boolean", default: false },
  },
});

if (values.help) {
  console.log(HELP);
  process.exit(0);
}

const controlPort = Number(values.control);

if (positionals[0] === "ctl") {
  const answer = await fetch(`http://127.0.0.1:${controlPort}/ctl`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ args: positionals.slice(1) }) }).then((response) => response.text());
  console.log(answer);
  const code = answer.match(/^fuyu-pair:\S+|^\S{120,}$/m)?.[0];
  if (values.sim && code) execFileSync("xcrun", ["simctl", "pbcopy", values.sim], { input: code });
  process.exit(0);
}

const scenario = positionals[0] ?? "normal";
if (!SCENARIOS.includes(scenario)) {
  console.error(`没有这个场景：${scenario}\n${HELP}`);
  process.exit(1);
}

function readStored() {
  try {
    return JSON.parse(readFileSync(values.state, "utf8"));
  } catch {
    return {};
  }
}

const stored = readStored();
const identity = stored.identity ? await loadIdentity(stored.identity) : await createIdentity();
const desktop = { id: stored.desktopId ?? `fake-${toBase64Url(randomBytes(9))}`, name: values.name };
const room = stored.room ?? `room-${toBase64Url(randomBytes(12))}`;
let devices = stored.devices ?? [];

function persist() {
  mkdirSync(dirname(values.state), { recursive: true });
  writeFileSync(values.state, JSON.stringify({ identity: { publicKey: identity.publicKey, privateJwk: identity.privateJwk }, desktopId: desktop.id, room, devices }), { mode: 0o600 });
}

const state = createState(scenario, desktop.name);
let pairAnswer = "accept";

const gateway = new DesktopGateway({
  identity,
  desktop,
  devices,
  welcome: () => fakeWelcomePayload(state),
  onDevicesChanged: (list) => {
    devices = list.map(({ link, ...device }) => device);
    persist();
  },
  onPairRequest: async ({ name, code, signal }) => {
    console.log(`[pair-request] ${name} 核对码 ${code} -> ${pairAnswer}`);
    if (pairAnswer === "hang") return new Promise((resolve) => signal.addEventListener("abort", () => resolve(false), { once: true }));
    await new Promise((resolve) => setTimeout(resolve, 3000));
    return pairAnswer === "accept";
  },
});

const events = {
  appended: (sessionId, message) => void gateway.emit("transcript.appended", { provider: providerOf(sessionId), sessionId, messages: [message] }),
  closed: (id) => {
    void gateway.emit("approvals.closed", { id });
    void gateway.emit("agents.changed", { approvals: true });
  },
  todos: () => void gateway.emit("todos.changed", {}),
  sessions: () => void gateway.emit("agents.changed", {}),
  clipboardCaptured: (item) => void gateway.emit("surfaces.changed", { plugin: "builtin:clipboard", surface: "clipboard", event: "captured", data: { id: item.id, kind: item.kind, copiedAt: item.copiedAt, bytes: item.image?.bytes ?? 0, item } }),
  clipboardChanged: () => void gateway.emit("surfaces.changed", { plugin: "builtin:clipboard", surface: "clipboard", event: "changed", data: { at: Date.now() } }),
  keepAwake: (payload) => void gateway.emit("desktop.keepAwake", payload),
};

function providerOf(sessionId) {
  return { "s-ask": "codex", "s-run": "cursor", "s-done": "opencode", "s-fail": "gemini" }[sessionId] ?? "claudeCode";
}

gateway.handlers = createHandlers(state, events);

const host = values.lan || values.announce ? "0.0.0.0" : "127.0.0.1";
const port = Number(values.port);
let direct = null;
let relayUrl = null;

async function up() {
  if (direct) return;
  direct = startDirectServer({ gateway, desktopId: desktop.id, host, port });
  await direct.ready;
}

async function down() {
  const current = direct;
  direct = null;
  await current?.close();
}

function refresh() {
  for (const [name, data] of [["agents.changed", {}], ["todos.changed", {}], ["surfaces.changed", { list: true }], ["approvals.closed", {}]]) void gateway.emit(name, data);
}

function pairingCode() {
  const { token, expiresAt } = gateway.createPairingToken();
  const lan = [`ws://127.0.0.1:${port}/ws`, ...(values.lan ? lanAddresses().map((address) => `ws://${address}:${port}/ws`) : [])];
  return encodePairing({ desktop: { id: desktop.id, publicKey: identity.publicKey, name: desktop.name }, endpoints: { lan, relay: relayUrl ? { url: relayUrl, room } : null }, token, expiresAt, ...fakeWelcomePayload(state) });
}

const commands = {
  status: () => `场景 ${state.scenario} · 直连口 ${direct ? port : "已停"} · 连接 ${direct?.connections() ?? 0} · 已配对 ${devices.length} · 待批 ${state.approvals.length} · 慢 ${state.slowMs}ms · 报错 ${[...state.failing.keys()].join(",") || "无"}`,
  pair: () => pairingCode(),
  "pair-request": (answer) => {
    pairAnswer = ["accept", "reject", "hang"].includes(answer) ? answer : "accept";
    return pairAnswer;
  },
  scenario: (name) => {
    if (!SCENARIOS.includes(name)) return `没有这个场景：${name}`;
    resetScenario(state, name);
    refresh();
    return `场景 ${name}`;
  },
  approve: (kind = "command") => {
    if (!APPROVAL_KINDS.includes(kind)) return `没有这种审批：${kind}（${APPROVAL_KINDS.join(" | ")}）`;
    const items = addApproval(state, kind);
    for (const item of items) {
      const payload = state.scenario === "old" && item.kind === "question" ? (({ questions: _q, ...rest }) => ({ ...rest, canDecide: false }))(item) : item;
      void gateway.emit("approvals.arrived", payload);
    }
    void gateway.emit("agents.changed", { approvals: true });
    return `新审批 ${items.map((item) => `#${item.id} ${item.toolName}`).join("、")}`;
  },
  "last-answers": () => (state.lastAnswers ? JSON.stringify(state.lastAnswers, null, 2) : "还没有收到提问回答"),
  output: (mode) => {
    if (!OUTPUT_MODES.includes(mode)) return `没有这种输出：${mode}（${OUTPUT_MODES.join(" | ")}）`;
    state.outputMode = mode;
    return `完整输出 ${mode}`;
  },
  stream: (sessionId = "s-run", ending = "done") => {
    if (!STREAM_ENDINGS.includes(ending)) return `没有这种结束方式：${ending}（${STREAM_ENDINGS.join(" | ")}）`;
    void runStream({
      ending,
      supported: state.scenario !== "old",
      baseSeq: lastSeqOf(state, sessionId),
      emit: (data) => void gateway.emit("transcript.stream", { provider: providerOf(sessionId), sessionId, ...data }),
      finish: (id, text) => events.appended(sessionId, appendMessage(state, sessionId, text, "assistant", id)),
      drop: async () => {
        await down();
        await new Promise((resolve) => setTimeout(resolve, 3000));
        await up();
      },
    });
    return `开始往 ${sessionId} 推（${ending}，约 16 秒）`;
  },
  plan: (sessionId, action) => runPlan({ state, events, append: (id, role, blocks) => appendBlocks(state, id, role, blocks), sessionId, action }),
  tool: (sessionId = "s-run", seconds = "30") => {
    const callId = `run-${Date.now()}`;
    events.appended(sessionId, appendBlocks(state, sessionId, "assistant", [{ kind: "toolUse", callId, name: "Bash", input: JSON.stringify({ command: "pnpm test:changed" }) }]));
    setTimeout(() => events.appended(sessionId, appendBlocks(state, sessionId, "user", [{ kind: "toolResult", callId, name: "Bash", output: "ok", isError: false, truncated: true }])), Number(seconds) * 1000);
    return `${sessionId} 上有个命令在跑，${seconds} 秒后出结果`;
  },
  "close-approval": () => {
    const item = state.approvals.shift();
    if (!item) return "没有待批";
    events.closed(item.id);
    return `已处理 #${item.id}`;
  },
  append: (sessionId, ...words) => {
    events.appended(sessionId, appendMessage(state, sessionId, words.join(" ")));
    return "ok";
  },
  reply: (mode = "cli", code = "INPUT_NOT_EMPTY") => {
    if (!REPLY_MODES.includes(mode)) return `没有这种回复方式：${mode}（${REPLY_MODES.join(" | ")}）`;
    const wasLocked = state.reply.mode === "locked";
    state.reply = { mode, code };
    if (mode === "locked") void gateway.emit("desktop.lock", { locked: true });
    else if (wasLocked) void gateway.emit("desktop.lock", { locked: false });
    refresh();
    return mode === "fail" ? `回复 Claude 桌面版时报 ${code}` : `回复方式 ${mode}`;
  },
  steer: (mode, stop, code) => steerCommand(state, refresh, mode, stop, code),
  bump: (sessionId) => bumpCommand(state, refresh, sessionId),
  slash: (mode = "default") => {
    if (!SLASH_MODES.includes(mode)) return `没有这种斜杠命令模式：${mode}（${SLASH_MODES.join(" | ")}）`;
    state.slashMode = mode;
    refresh();
    return `斜杠命令模式 ${mode}`;
  },
  newsession: (mode) => runNewSessionCommand(state, refresh, mode),
  usage: (mode = "normal") => {
    if (!USAGE_MODES.includes(mode)) return `没有这种额度模式：${mode}（${USAGE_MODES.join(" | ")}）`;
    state.usageMode = mode;
    const now = Date.now();
    void gateway.emit("agents.usageChanged", { readAt: now });
    const alert = quotaAlertForMode(mode, now);
    if (alert) void gateway.emit("agents.quotaAlert", alert);
    void gateway.emit("agents.changed", {});
    return `AI 额度模式 ${mode}${alert ? `（已推 ${alert.level} 事件）` : ""}`;
  },
  "push-state": () => state.push.formatState(),
  "push-log": () => state.push.formatLog(),
  "push-event": (kind = "attention", sessionId) => {
    if (!PUSH_EVENT_KINDS.includes(kind)) return `没有这种推送事件：${kind}（${PUSH_EVENT_KINDS.join(" | ")}）`;
    const sid = sessionId ?? { approval: "s-need", attention: "s-ask", done: "s-done", error: "s-fail", quota: "s-quota" }[kind];
    const provider = kind === "quota" ? "claudeCode" : providerOf(sid);
    if (kind === "approval") commands.approve("command");
    else if (kind === "quota") commands.usage("exhausted");
    else void gateway.emit("agents.changed", {});
    return formatPushResults(state.push.simulateEvent(buildFakePushEvent(kind, desktop.name, provider, sid)));
  },
  "push-burst": (sessionId = "s-run") => {
    const event = { ...buildFakePushEvent("error", desktop.name, providerOf(sessionId), sessionId), coalesced: 3 };
    void gateway.emit("agents.changed", {});
    return formatPushResults(state.push.simulateEvent(event));
  },
  "clip-grant": (level = "write") => {
    const levels = ["none", "read", "write", "control"];
    if (!levels.includes(level)) return `没有这个档位：${level}（${levels.join(" | ")}）`;
    for (const item of ["read", "write", "control"]) state.revoked.delete(`builtin:clipboard:${item}`);
    if (level === "none") {
      state.revoked.add("builtin:clipboard:read");
      state.revoked.add("builtin:clipboard:write");
      state.revoked.add("builtin:clipboard:control");
    } else if (level === "read") {
      state.revoked.add("builtin:clipboard:write");
      state.revoked.add("builtin:clipboard:control");
    } else if (level === "write") {
      state.revoked.add("builtin:clipboard:control");
    }
    void gateway.emit("surfaces.changed", { list: true });
    return `剪贴板档位 ${level}`;
  },
  "clip-list": () => {
    const items = state.clipsInitialized ? state.clips : [];
    if (!items.length) return "剪贴板尚未初始化或为空";
    return items.map((item) => `${item.id} ${item.favorite ? "★" : "☆"} [${item.kind}] ${item.kind === "image" ? `${item.image?.width}x${item.image?.height} (${item.image?.bytes}B)` : item.text.slice(0, 40)}`).join("\n");
  },
  lock: (mode = "on") => {
    if (mode !== "on" && mode !== "off") return "用法：lock <on|off>";
    if (mode === "on") {
      if (state.reply.mode !== "locked") state.unlockedReply = { ...state.reply };
      state.reply = { mode: "locked" };
      void gateway.emit("desktop.lock", { locked: true });
      refresh();
      return "电脑已锁屏（已推 desktop.lock）";
    }
    state.reply = state.unlockedReply ? { ...state.unlockedReply } : { mode: "desktop" };
    state.unlockedReply = null;
    void gateway.emit("desktop.lock", { locked: false });
    refresh();
    return `电脑已解锁，恢复为 ${state.reply.mode}（已推 desktop.lock）`;
  },
  awake: (mode = "on") => runAwakeCommand(state, events, mode),
  live: (mode = "state", category = "running") => runLiveCommand(state, events, addApproval, mode, category, sessionsOf),
  sent: () =>
    state.sentLog.length
      ? state.sentLog
          .map((item, index) => `${index + 1}. [${item.sessionId}]${item.attachments?.length ? ` (+${item.attachments.length} 附件)` : ""} ${item.text}`)
          .join("\n")
      : "还没有收到回复",
  attachments: () =>
    state.attachmentsLog.length
      ? state.attachmentsLog.map((item, index) => `${index + 1}. [${item.sessionId}] ${item.name} (${item.bytes}B) -> ${item.path}`).join("\n")
      : "还没有收到附件",
  history: (mode = "on") => {
    state.history = mode !== "off";
    return state.history ? "能翻更早的" : "只给最近 200 条（断开重连后生效）";
  },
  slow: (ms) => {
    state.slowMs = Number(ms) || 0;
    return `慢 ${state.slowMs}ms`;
  },
  fail: (method, code = "FAILED") => {
    if (method === "off") state.failing.clear();
    else state.failing.set(method, code);
    refresh();
    return `报错 ${[...state.failing].map((entry) => entry.join("=")).join(",") || "无"}`;
  },
  drop: async () => {
    await down();
    await up();
    return "ok";
  },
  down: async () => {
    await down();
    return "直连口已停";
  },
  up: async () => {
    await up();
    return "直连口已恢复";
  },
  revoke: () => {
    for (const device of gateway.listDevices()) gateway.revoke(device.id);
    return "已移除";
  },
};

await up();
persist();

if (values["relay-port"]) {
  const relay = createRelayServer({ env: {}, config: { port: Number(values["relay-port"]), host: "127.0.0.1" } });
  const { port: relayPort } = await relay.listen();
  relayUrl = `ws://127.0.0.1:${relayPort}/ws`;
  connectDesktopRelay({ gateway, url: relayUrl, room, desktopId: desktop.id, onStatus: (status) => console.log(`[relay] ${status.state}`) });
}

if (values.announce) startAnnouncer({ desktopId: desktop.id, name: desktop.name, publicKey: identity.publicKey, port, onError: (error) => console.log(`[mdns] ${error.message}`) });

createServer((request, response) => {
  if (request.method !== "POST" || request.url !== "/ctl" || request.headers.origin) {
    response.writeHead(404).end();
    return;
  }
  let body = "";
  request.on("data", (chunk) => (body += chunk));
  request.on("end", async () => {
    try {
      const [name = "status", ...args] = JSON.parse(body).args ?? [];
      response.end(Object.hasOwn(commands, name) ? await commands[name](...args) : HELP);
    } catch (error) {
      response.writeHead(500).end(String(error?.message ?? error));
    }
  });
}).listen(controlPort, "127.0.0.1");

console.log(`假电脑已启动：场景 ${scenario}，直连口 ${host}:${port}，控制口 127.0.0.1:${controlPort}，状态文件 ${values.state}`);
