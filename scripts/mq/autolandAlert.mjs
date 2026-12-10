import { spawnSync } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";

export const ALERT_FILE = "land-alert.json";
export const PUSHER_NAME = "[推手]";

export function dispatchDir(env = process.env) {
  return env.FUYU_DISPATCH_DIR?.trim() || path.join(os.homedir(), ".fuyu-dispatch");
}

export function readAlert(dir) {
  try {
    return JSON.parse(readFileSync(path.join(dir, ALERT_FILE), "utf8"));
  } catch {
    return existsSync(path.join(dir, ALERT_FILE)) ? { kind: "unreadable" } : null;
  }
}

export function selfcheck(dir, line, now = new Date()) {
  mkdirSync(dir, { recursive: true });
  appendFileSync(path.join(dir, "selfcheck.log"), `${now.toISOString()} autoland: ${line}\n`);
}

export function alertMessage(alert) {
  return [
    `[autoland] ${alert.summary}`,
    alert.pr ? `PR：#${alert.pr}` : null,
    alert.failed?.length ? `挂的项：${alert.failed.join("、")}` : null,
    alert.batch ? `这一批：${alert.commits} 个提交，到 ${alert.batch.slice(0, 9)}` : null,
    alert.log ? `日志：${alert.log}` : null,
    `报警文件：${alert.file}（处理完删掉它，autoland 下一轮自动恢复）`,
  ].filter(Boolean).join("\n");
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

export function wakePusher(message, { env = process.env, spawn = spawnSync, name = env.FUYU_AUTOLAND_PUSHER || PUSHER_NAME, cwd = os.tmpdir() } = {}) {
  if (env.FUYU_AUTOLAND_NO_WAKE === "1") return { ok: false, why: "FUYU_AUTOLAND_NO_WAKE=1" };
  const result = spawn("claude", ["-p", "--model", "haiku", "--allowedTools", "ListAgents,SendMessage", "--", wakePrompt(name, message)], {
    cwd,
    encoding: "utf8",
    timeout: 180_000,
    stdio: ["ignore", "pipe", "pipe"],
    shell: process.platform === "win32",
  });
  const out = `${result.stdout ?? ""}`;
  if (result.status === 0 && /\bSENT\b/.test(out)) return { ok: true };
  const why = result.error?.message || (/NOT_FOUND/.test(out) ? `没找到名字以 ${name} 开头的会话` : `claude 退出码 ${result.status}`);
  return { ok: false, why };
}

export function notify(title, text, { platform = process.platform, spawn = spawnSync } = {}) {
  if (platform !== "darwin") return false;
  const quote = (value) => `"${String(value).replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, " ")}"`;
  return spawn("osascript", ["-e", `display notification ${quote(text)} with title ${quote(title)}`], { stdio: "ignore" }).status === 0;
}

export function raiseAlert(dir, alert, { now = new Date(), wake = wakePusher, notifyUser = notify, log = console.log } = {}) {
  mkdirSync(dir, { recursive: true });
  const file = path.join(dir, ALERT_FILE);
  const record = { at: now.toISOString(), ...alert, file };
  writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
  const message = alertMessage(record);
  const woke = wake(message);
  selfcheck(dir, `${alert.summary}${alert.pr ? ` PR #${alert.pr}` : ""}；${woke.ok ? "已叫醒推手会话" : `没叫醒推手会话（${woke.why}），只写了报警文件`}；日志 ${alert.log ?? "-"}`, now);
  notifyUser("浮屿 autoland", alert.summary);
  log(message);
  return { record, woke };
}
