import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { alive } from "../heavy/queue.mjs";
import { barkConfig, createNotifier } from "../release/notify.mjs";

export const PUSHER_FILE = "pusher.json";
export const PUSHER_NAME = "[推手]";
export const PUSHER_TITLE = "[推手] 推 PR 与发版";
const SESSION_ID = /^local_[0-9a-f][0-9a-f-]{7,}$/;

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

function askClaude(tools, prompt, { spawn, cwd }) {
  const result = spawn("claude", ["-p", "--model", "haiku", "--allowedTools", tools, "--", prompt], {
    cwd,
    encoding: "utf8",
    timeout: 180_000,
    stdio: ["ignore", "pipe", "pipe"],
    shell: process.platform === "win32",
  });
  const out = `${result.stdout ?? ""}`;
  return { sent: result.status === 0 && /\bSENT\b/.test(out) && !/NOT[ _]SENT|FAILED/.test(out), out, status: result.status, error: result.error };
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

export function wakeById(message, { dir, env = process.env, spawn = spawnSync, platform = process.platform, isAlive = alive, sleep = pause, waitMs = 45_000, cwd = os.tmpdir() } = {}) {
  const pusher = readPusher(dir);
  if (!pusher) return { ok: false, why: `${path.join(dir, PUSHER_FILE)} 没有推手会话 ID` };
  const sessions = sessionsDir(env);
  let entry = liveSession(pusher.sessionId, { dir: sessions, isAlive });
  if (!entry) {
    if (platform !== "darwin") return { ok: false, why: `${pusher.sessionId} 没有进程，${platform} 上不会拉起` };
    spawn("open", [`claude://claude.ai/epitaxy/${pusher.sessionId}`], { stdio: "ignore" });
    for (let waited = 0; !entry && waited < waitMs; waited += 3_000) {
      sleep(3_000);
      entry = liveSession(pusher.sessionId, { dir: sessions, isAlive });
    }
    if (!entry) return { ok: false, why: `打开 ${pusher.sessionId} 后 ${Math.round(waitMs / 1000)} 秒没等到它的进程` };
  }
  const result = askClaude("SendMessage", sendPrompt(entry.name, message), { spawn, cwd });
  if (result.sent) return { ok: true, via: `按 ID ${pusher.sessionId}（${entry.name}）` };
  return { ok: false, why: result.error?.message || `按名字「${entry.name}」发送没成功（claude 退出码 ${result.status}）` };
}

export function wakeByName(message, { env = process.env, spawn = spawnSync, name = env.FUYU_AUTOLAND_PUSHER || PUSHER_NAME, cwd = os.tmpdir() } = {}) {
  const result = askClaude("ListAgents,SendMessage", wakePrompt(name, message), { spawn, cwd });
  if (result.sent) return { ok: true, via: `按名字 ${name}` };
  return { ok: false, why: result.error?.message || (/NOT_FOUND/.test(result.out) ? `没找到名字以 ${name} 开头的会话` : `claude 退出码 ${result.status}`) };
}

export function barkLander(summary, { dir, env = process.env, notifier } = {}) {
  const title = readPusher(dir)?.title || PUSHER_TITLE;
  const bark = notifier ?? createNotifier({ config: barkConfig(env), prefix: "浮屿 autoland " });
  return bark.send("叫不醒推手", `打开「${title}」处理：${summary}`, { level: "timeSensitive" });
}

export function wakeLander(dir, message, summary, { env = process.env, byId = wakeById, byName = wakeByName, bark = barkLander } = {}) {
  const tried = [];
  if (env.FUYU_AUTOLAND_NO_WAKE === "1") tried.push("FUYU_AUTOLAND_NO_WAKE=1");
  else {
    for (const step of [byId, byName]) {
      const result = step(message, { dir, env });
      if (result.ok) return { ok: true, via: result.via, tried };
      tried.push(result.why);
    }
  }
  return { ok: false, tried, barked: Boolean(bark(summary, { dir, env })) };
}

export function wakeNote(woke) {
  if (woke.ok) return `已叫醒推手会话（${woke.via}${woke.tried.length ? `；之前 ${woke.tried.join("；")}` : ""}）`;
  return `没叫醒推手会话（${woke.tried.join("；")}），${woke.barked ? "已推 Bark" : "Bark 也没推成"}`;
}
