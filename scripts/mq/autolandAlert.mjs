import { spawnSync } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { formatMinutes } from "./autolandPlan.mjs";
import { retryWakes, wakeLander, wakeNote } from "./autolandWake.mjs";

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
    alert.startedAt ? `开始验证：${alert.startedAt}；land-log「等待」写约 ${formatMinutes(alert.waitMinutes ?? 0)}，「用时」从开始验证算到合入` : null,
    alert.kind === "manual" && alert.files?.length ? `要审的文件：${alert.files.slice(0, 20).join("、")}${alert.files.length > 20 ? ` 等 ${alert.files.length} 个` : ""}` : null,
    alert.log ? `日志：${alert.log}` : null,
    `报警文件：${alert.file}（处理完删掉它，autoland 下一轮自动恢复）`,
  ].filter(Boolean).join("\n");
}

export function notify(title, text, { platform = process.platform, spawn = spawnSync } = {}) {
  if (platform !== "darwin") return false;
  const quote = (value) => `"${String(value).replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, " ")}"`;
  return spawn("osascript", ["-e", `display notification ${quote(text)} with title ${quote(title)}`], { stdio: "ignore" }).status === 0;
}

export function raiseAlert(dir, alert, { now = new Date(), wake = (message, summary, ref) => wakeLander(dir, message, summary, { ref, now }), notifyUser = notify, log = console.log } = {}) {
  mkdirSync(dir, { recursive: true });
  const file = path.join(dir, ALERT_FILE);
  const record = { at: now.toISOString(), ...alert, file };
  writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
  const message = alertMessage(record);
  const woke = wake(message, alert.summary, { file: ALERT_FILE, at: record.at, batch: alert.batch });
  selfcheck(dir, `${alert.summary}${alert.pr ? ` PR #${alert.pr}` : ""}；${wakeNote(woke)}；日志 ${alert.log ?? "-"}`, now);
  notifyUser("浮屿 autoland", alert.summary);
  log(message);
  return { record, woke };
}

export function reviewMessage(review) {
  const short = review.batch.slice(0, 9);
  const files = review.files.slice(0, 20);
  return [
    `[autoland] ${review.summary}`,
    `这一批：${review.commits} 个提交，到 ${short}；${review.startedAt} 开始 mq:verify，最早的提交等了约 ${formatMinutes(review.waitMinutes)}`,
    `受保护文件：${files.join("、")}${review.files.length > files.length ? ` 等 ${review.files.length} 个` : ""}`,
    `看 diff：git diff ${review.base}...${short} -- ${files.join(" ")}`,
    `日志：${review.log}`,
    "这条不写报警文件，只为让审 diff 和验证并行；验完 autoland 会再写报警叫你推。",
  ].join("\n");
}

export function requestReview(dir, review, { now = new Date(), wake = (message, summary, ref) => wakeLander(dir, message, summary, { ref, now }), log = console.log } = {}) {
  const message = reviewMessage(review);
  const open = readAlert(dir);
  const woke = wake(message, review.summary, { file: ALERT_FILE, at: open?.batch === review.batch ? open.at : null, batch: review.batch, review: true });
  selfcheck(dir, `${review.summary}；${wakeNote(woke)}；日志 ${review.log}`, now);
  log(message);
  return { woke };
}

export function retryAlerts(dir, { log = console.log, ...options } = {}) {
  for (const { entry, woke } of retryWakes(dir, options)) {
    const line = `重试叫醒（${entry.summary}）；${wakeNote(woke)}`;
    if (woke.ok || woke.barked) selfcheck(dir, line, options.now);
    log(`[autoland] ${line}`);
  }
}
