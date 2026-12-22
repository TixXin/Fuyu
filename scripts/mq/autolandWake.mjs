import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { alive } from "../heavy/queue.mjs";
import { barkConfig, createNotifier } from "../release/notify.mjs";
import { dropHandled, pendingMessage, pushDue, readWakeState, rememberWake, writeWakeState } from "./autolandPending.mjs";

export const PUSHER_FILE = "pusher.json";
export const PUSHER_NAME = "[推手]";
export const PUSHER_TITLE = "[推手] 推 PR 与发版";
const SESSION_ID = /^local_[0-9a-f][0-9a-f-]{7,}$/;
const LOGIN_LOST = /failed to authenticate|claude auth login|run \/login|not logged in|invalid api key|authentication_error|oauth token (?:has )?(?:expired|been revoked|revoked)|api error: 401/i;
const TELLING = /fail|error|denied|limit|expired|invalid|unable|cannot|can't|not |overloaded|timed? ?out/i;
const REASON_MAX = 160;

const pause = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

export function readPusher(dir) {
  try {
    const pusher = JSON.parse(readFileSync(path.join(dir, PUSHER_FILE), "utf8"));
    return SESSION_ID.test(pusher?.sessionId ?? "") ? pusher : null;
  } catch {
    return null;
  }
}

export function sessionsDir(env = process.env) {
  return env.FUYU_CLAUDE_SESSIONS_DIR?.trim() || path.join(os.homedir(), ".claude", "sessions");
}

export function liveSession(id, { dir, isAlive = alive } = {}) {
  let files = [];
  try {
    files = readdirSync(dir).filter((file) => file.endsWith(".json"));
  } catch {
    return null;
  }
  for (const file of files) {
    try {
      const entry = JSON.parse(readFileSync(path.join(dir, file), "utf8"));
      if (entry?.hostSessionId === id && entry.name && Number.isInteger(entry.pid) && isAlive(entry.pid)) return entry;
    } catch {
      continue;
    }
  }
  return null;
}

export function cleanReason(output) {
  const lines = String(output ?? "").replace(/\x1b\[[0-9;]*m/g, "").split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  const line = (lines.find((item) => LOGIN_LOST.test(item)) ?? lines.find((item) => TELLING.test(item)) ?? lines.at(-1) ?? "")
    .replace(/[^\s@<>"'()]+@[^\s@<>"'()]+\.[a-z]{2,}/gi, "<邮箱>")
    .replace(/\bbearer\s+\S+/gi, "<密钥>")
    .replace(/\b((?:[\w-]*(?:token|key|secret|password))["']?\s*[:=]\s*)["']?[^\s"',;]+/gi, "$1<密钥>")
    .replace(/\b(?:sk-[\w-]{6,}|eyJ[\w.-]{10,}|[\w+=-]{32,})/g, "<密钥>");
  return line.length > REASON_MAX ? `${line.slice(0, REASON_MAX - 1)}…` : line;
}

function askClaude(tools, prompt, { spawn, cwd }) {
  const result = spawn("claude", ["-p", "--model", "haiku", "--allowedTools", tools, "--", prompt], {
    cwd,
    encoding: "utf8",
    timeout: 180_000,
    stdio: ["ignore", "pipe", "pipe"],
    shell: process.platform === "win32",
  });
  const out = `${result.stdout ?? ""}`;
  const all = `${result.stderr ?? ""}\n${out}`;
  const reason = cleanReason(result.error?.message || all);
  return {
    sent: result.status === 0 && /\bSENT\b/.test(out) && !/NOT[ _]SENT|FAILED/.test(out),
    out,
    signedIn: result.status === 0,
    loginLost: result.status !== 0 && LOGIN_LOST.test(all),
    why: result.error ? reason : `claude 退出码 ${result.status}${reason ? `：${reason}` : ""}`,
  };
}

export function sendPrompt(name, message) {
  return [
    `Call SendMessage exactly once with "to" set to ${JSON.stringify(name)} and "message" set to the text between the markers below, copied exactly.`,
    "If the tool result says it succeeded, print SENT. Otherwise print FAILED. Do nothing else.",
    "<<<",
    message,
    ">>>",
  ].join("\n");
}

export function wakePrompt(name, message) {
  return [
    `Call ListAgents once. Find the peer session whose name starts with "${name}".`,
    "If there is exactly one, call SendMessage to it with the text between the markers below, copied exactly, then print SENT.",
    "If there is none or more than one, print NOT_FOUND and send nothing. Do nothing else.",
    "<<<",
    message,
    ">>>",
  ].join("\n");
}

export function wakeById(message, { dir, env = process.env, spawn = spawnSync, platform = process.platform, isAlive = alive, sleep = pause, waitMs = 45_000, cwd = os.tmpdir(), launch = true } = {}) {
  const pusher = readPusher(dir);
  if (!pusher) return { ok: false, why: `${path.join(dir, PUSHER_FILE)} 没有推手会话 ID` };
  const sessions = sessionsDir(env);
  let entry = liveSession(pusher.sessionId, { dir: sessions, isAlive });
  if (!entry) {
    if (platform !== "darwin") return { ok: false, why: `${pusher.sessionId} 没有进程，${platform} 上不会拉起` };
    if (!launch) return { ok: false, why: `${pusher.sessionId} 没有进程，重试时不再打开窗口` };
    spawn("open", [`claude://claude.ai/epitaxy/${pusher.sessionId}`], { stdio: "ignore" });
    for (let waited = 0; !entry && waited < waitMs; waited += 3_000) {
      sleep(3_000);
      entry = liveSession(pusher.sessionId, { dir: sessions, isAlive });
    }
    if (!entry) return { ok: false, why: `打开 ${pusher.sessionId} 后 ${Math.round(waitMs / 1000)} 秒没等到它的进程` };
  }
  const result = askClaude("SendMessage", sendPrompt(entry.name, message), { spawn, cwd });
  if (result.sent) return { ok: true, via: `按 ID ${pusher.sessionId}（${entry.name}）` };
  return { ok: false, why: `按名字「${entry.name}」发送没成功（${result.why}）`, signedIn: result.signedIn, loginLost: result.loginLost };
}

export function wakeByName(message, { env = process.env, spawn = spawnSync, name = env.FUYU_AUTOLAND_PUSHER || PUSHER_NAME, cwd = os.tmpdir() } = {}) {
  const result = askClaude("ListAgents,SendMessage", wakePrompt(name, message), { spawn, cwd });
  if (result.sent) return { ok: true, via: `按名字 ${name}` };
  return { ok: false, why: /NOT_FOUND/.test(result.out) ? `没找到名字以 ${name} 开头的会话` : result.why, signedIn: result.signedIn, loginLost: result.loginLost };
}

function landerBark(env, notifier) {
  return notifier ?? createNotifier({ config: barkConfig(env), prefix: "浮屿 autoland " });
}

export function barkLander(summary, { dir, env = process.env, notifier, reason } = {}) {
  const title = readPusher(dir)?.title || PUSHER_TITLE;
  return landerBark(env, notifier).send("叫不醒推手", `打开「${title}」处理：${summary}${reason ? `\n没叫醒的原因：${reason}` : ""}`, { level: "timeSensitive" });
}

export function barkLogin(summary, { env = process.env, notifier, platform = process.platform } = {}) {
  const terminal = platform === "darwin" ? "Mac 终端" : "这台 Windows 的终端";
  return landerBark(env, notifier).send("Claude 登录失效", `在 ${terminal}跑 claude auth login 重新登录，登录好后自动补发，不用再做别的。\n在等推手处理：${summary}`, { level: "timeSensitive" });
}

function tryWake(entry, { dir, env, launch, byId, byName }) {
  if (env.FUYU_AUTOLAND_NO_WAKE === "1") return { ok: false, tried: ["FUYU_AUTOLAND_NO_WAKE=1"], skipped: true };
  const tried = [];
  let signedIn = false;
  for (const step of [byId, byName]) {
    const result = step(pendingMessage(entry), { dir, env, launch });
    if (result.ok) return { ok: true, via: result.via, tried };
    tried.push(result.why);
    if (result.loginLost) return { ok: false, tried, loginLost: true };
    signedIn ||= Boolean(result.signedIn);
  }
  return { ok: false, tried, signedIn };
}

function deliver(dir, entry, { env = process.env, now = new Date(), byId = wakeById, byName = wakeByName, bark = barkLander, login = barkLogin } = {}) {
  const woke = tryWake(entry, { dir, env, launch: !readWakeState(dir).login && !entry.pushedAt, byId, byName });
  const state = readWakeState(dir);
  if (woke.ok) {
    writeWakeState(dir, { login: null, pending: state.pending.filter((item) => item.file !== entry.file) });
    return woke;
  }
  const at = now.toISOString();
  const reason = woke.tried.at(-1);
  if (woke.loginLost) {
    const known = state.login ?? { since: at, reason, pushedAt: null };
    const barked = !known.pushedAt && Boolean(login(entry.summary, { dir, env }));
    writeWakeState(dir, { ...state, login: { ...known, reason, pushedAt: barked ? at : known.pushedAt } });
    return { ...woke, barked, told: Boolean(known.pushedAt) };
  }
  const next = { ...entry, since: entry.since ?? at, misses: entry.misses + 1 };
  const due = !next.pushedAt && (woke.skipped || pushDue(next, now));
  const barked = due && Boolean(bark(next.summary, { dir, env, reason }));
  if (barked) next.pushedAt = at;
  writeWakeState(dir, { login: woke.signedIn ? null : state.login, pending: state.pending.map((item) => (item.file === entry.file ? next : item)) });
  return { ...woke, barked, told: Boolean(entry.pushedAt), due, misses: next.misses };
}

export function wakeLander(dir, message, summary, { ref, ...options }) {
  return deliver(dir, rememberWake(dir, message, summary, ref), options);
}

export function retryWakes(dir, { landed, ...options } = {}) {
  const results = [];
  for (const entry of dropHandled(dir, landed)) {
    const woke = deliver(dir, entry, options);
    results.push({ entry, woke });
    if (woke.loginLost) break;
  }
  return results;
}

export function wakeNote(woke) {
  if (woke.ok) return `已叫醒推手会话（${woke.via}${woke.tried.length ? `；之前 ${woke.tried.join("；")}` : ""}）`;
  const failed = `没叫醒推手会话（${woke.tried.join("；")}），`;
  if (woke.loginLost) return `${failed}claude 登录失效，${woke.barked ? "已推 Bark 请用户重新登录" : woke.told ? "这次失效已推过 Bark，登录好后自动补发" : "Bark 没推成，下一轮再推"}`;
  if (woke.barked) return `${failed}已推 Bark`;
  if (woke.told) return `${failed}已推过 Bark，下一轮再试`;
  if (woke.due) return `${failed}Bark 也没推成，下一轮再试`;
  return `${failed}第 ${woke.misses} 次没送到，先不推手机，下一轮再试`;
}
