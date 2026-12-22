import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { notify } from "../mq/autolandAlert.mjs";
import { wakeLander, wakeNote } from "../mq/autolandWake.mjs";

export const STATE_FILE = "contributors-state.json";
export const ALERT_FILE = "contributors-alert.json";
export const ALERT_AFTER = 2;

export function readGuardState(dir) {
  try {
    const state = JSON.parse(readFileSync(path.join(dir, STATE_FILE), "utf8"));
    return {
      failures: Number.isInteger(state?.failures) ? state.failures : 0,
      pending: Array.isArray(state?.pending) ? state.pending.filter((item) => typeof item?.file === "string") : [],
      lastError: typeof state?.lastError === "string" ? state.lastError : null,
    };
  } catch {
    return { failures: 0, pending: [], lastError: null };
  }
}

function writeGuardState(dir, state) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(path.join(dir, STATE_FILE), `${JSON.stringify(state, null, 2)}\n`);
}

export function fileDigest(root, file) {
  const full = path.join(root, file);
  return existsSync(full) ? createHash("sha256").update(readFileSync(full)).digest("hex") : null;
}

export function ownLeftovers(root, dirty, pending) {
  if (dirty.length === 0 || pending.length === 0) return false;
  const recorded = new Map(pending.map((item) => [item.file, item.digest ?? null]));
  return dirty.every((item) => recorded.has(item.file) && recorded.get(item.file) === fileDigest(root, item.file));
}

export function recordPending(dir, root, files) {
  const state = readGuardState(dir);
  writeGuardState(dir, { ...state, pending: files.map((file) => ({ file, digest: fileDigest(root, file) })) });
}

export function recordSuccess(dir) {
  writeGuardState(dir, { failures: 0, pending: [], lastError: null });
  rmSync(path.join(dir, ALERT_FILE), { force: true });
}

export function recordFailure(dir, reason, { now = new Date(), raise = raiseContributorsAlert } = {}) {
  const state = readGuardState(dir);
  const failures = state.failures + 1;
  writeGuardState(dir, { ...state, failures, lastError: reason });
  if (failures < ALERT_AFTER) return { failures, alerted: false };
  raise(dir, { summary: `贡献者每日任务已连续失败 ${failures} 次：${reason}`, failures, reason, pending: state.pending.map((item) => item.file) }, { now });
  return { failures, alerted: true };
}

export function contributorsAlertMessage(alert) {
  return [
    `[contributors] ${alert.summary}`,
    alert.pending?.length ? `上次写出、还没提交的文件：${alert.pending.slice(0, 10).join("、")}${alert.pending.length > 10 ? ` 等 ${alert.pending.length} 个` : ""}` : null,
    "手动重跑：pnpm contributors:update --commit；日志：~/.fuyu-dispatch/contributors.out.log",
    `报警文件：${alert.file}（下次跑成功会自动删掉）`,
  ].filter(Boolean).join("\n");
}

export function raiseContributorsAlert(dir, alert, { now = new Date(), wake = (message, summary, ref) => wakeLander(dir, message, summary, { ref, now }), notifyUser = notify, log = console.log } = {}) {
  mkdirSync(dir, { recursive: true });
  const file = path.join(dir, ALERT_FILE);
  const record = { at: now.toISOString(), ...alert, file };
  writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
  const message = contributorsAlertMessage(record);
  const woke = wake(message, alert.summary, { file: ALERT_FILE, at: record.at });
  appendFileSync(path.join(dir, "selfcheck.log"), `${now.toISOString()} contributors: ${alert.summary}；${wakeNote(woke)}\n`);
  notifyUser("浮屿贡献者任务", alert.summary);
  log(message);
  return { record, woke };
}
