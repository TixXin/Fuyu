import { spawnSync } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { wakeLander, wakeNote } from "./autolandWake.mjs";

export const ALERT_FILE = "land-alert.json";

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

export function notify(title, text, { platform = process.platform, spawn = spawnSync } = {}) {
  if (platform !== "darwin") return false;
  const quote = (value) => `"${String(value).replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, " ")}"`;
  return spawn("osascript", ["-e", `display notification ${quote(text)} with title ${quote(title)}`], { stdio: "ignore" }).status === 0;
}

export function raiseAlert(dir, alert, { now = new Date(), wake = (message, summary) => wakeLander(dir, message, summary), notifyUser = notify, log = console.log } = {}) {
  mkdirSync(dir, { recursive: true });
  const file = path.join(dir, ALERT_FILE);
  const record = { at: now.toISOString(), ...alert, file };
  writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
  const message = alertMessage(record);
  const woke = wake(message, alert.summary);
  selfcheck(dir, `${alert.summary}${alert.pr ? ` PR #${alert.pr}` : ""}；${wakeNote(woke)}；日志 ${alert.log ?? "-"}`, now);
  notifyUser("浮屿 autoland", alert.summary);
  log(message);
  return { record, woke };
}
