import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { ALERT_FILE, dispatchDir, readAlert, selfcheck } from "./autolandAlert.mjs";
import { wakeLander, wakeNote } from "./autolandWake.mjs";

export const HOLD_STATE = "autoland-hold.json";
export const DEFAULT_HOLD_HOURS = 2;
export const MAX_HOLD_HOURS = 12;
const HOUR = 3_600_000;
const UNDATED_HOURS = 4;
const RELOG_HOURS = 1;
const USAGE = 'pnpm mq:autoland --hold "<原因>" [--hours <1-12>] | --resume';

export function holdRequest(args) {
  if (args.length === 1 && args[0] === "--resume") return { resume: true };
  if (args[0] !== "--hold") return { error: `用法：${USAGE}` };
  const reason = args[1]?.trim();
  if (!reason || reason.startsWith("--")) return { error: `--hold 后面写原因。用法：${USAGE}` };
  if (args.length === 2) return { reason, hours: DEFAULT_HOLD_HOURS };
  const hours = Number(args[3]);
  if (args[2] !== "--hours" || args.length !== 4 || !(hours > 0 && hours <= MAX_HOLD_HOURS)) return { error: `--hours 写 0 到 ${MAX_HOLD_HOURS} 之间的小时数。用法：${USAGE}` };
  return { reason, hours };
}

const isHandHold = (alert) => alert.kind === "manual" && !alert.batch;

export function holdExpiry(alert) {
  const until = Date.parse(alert.until ?? "");
  if (Number.isFinite(until)) return until;
  const at = Date.parse(alert.at ?? "");
  return isHandHold(alert) && Number.isFinite(at) ? at + UNDATED_HOURS * HOUR : null;
}

function readState(dir) {
  try {
    return JSON.parse(readFileSync(path.join(dir, HOLD_STATE), "utf8"));
  } catch {
    return {};
  }
}

export function openAlertRound(dir, alert, { now = Date.now(), dryRun = false, log = console.log, wake = wakeLander } = {}) {
  const key = `${alert.at ?? ""}|${alert.summary ?? alert.kind ?? ""}`;
  const saved = readState(dir);
  const state = saved.key === key ? saved : { key };
  const expiry = holdExpiry(alert);
  const expired = expiry !== null && now >= expiry;
  const file = path.join(dir, ALERT_FILE);
  if (dryRun || !state.loggedAt || now - state.loggedAt >= RELOG_HOURS * HOUR) {
    const when = expiry === null ? "" : expired ? `，已在 ${new Date(expiry).toISOString()} 过期` : `，到 ${new Date(expiry).toISOString()}`;
    log(`[autoland] 还有没处理的报警（${file}：${alert.summary ?? alert.kind}${when}），这一轮不推。推手处理完删掉它就恢复。`);
    state.loggedAt = now;
  }
  if (dryRun) return { expired, reminded: false };
  const due = expired && (!state.remindedAt || now - state.remindedAt >= UNDATED_HOURS * HOUR);
  if (due) {
    const summary = `按住推送已过期：${alert.summary ?? alert.kind}`;
    const message = [
      `[autoland] ${summary}`,
      `${alert.at ?? "?"} 按住，${new Date(expiry).toISOString()} 到期。过期不会自动推，等你决定：`,
      '还要按住：pnpm mq:autoland --hold "<原因>" --hours <小时数>',
      "可以推了：pnpm mq:autoland --resume",
    ].join("\n");
    const woke = wake(dir, message, summary, { ref: { file: ALERT_FILE, at: alert.at ?? null, batch: alert.batch ?? null }, now: new Date(now) });
    selfcheck(dir, `${summary}；${wakeNote(woke)}`, new Date(now));
    state.remindedAt = now;
  }
  writeFileSync(path.join(dir, HOLD_STATE), `${JSON.stringify(state)}\n`);
  return { expired, reminded: due };
}

export function holdCommand(args, { dir = dispatchDir(), now = Date.now(), log = console.log, error = console.error } = {}) {
  const request = holdRequest(args);
  if (request.error) {
    error(`[autoland] ${request.error}`);
    return 1;
  }
  const file = path.join(dir, ALERT_FILE);
  const open = readAlert(dir);
  if (open && !isHandHold(open)) {
    error(`[autoland] 现在挂着的不是手动按住，是报警：${open.summary ?? open.kind}。先处理它，处理完删掉 ${file}。`);
    return 1;
  }
  if (request.resume) {
    if (existsSync(file)) rmSync(file);
    selfcheck(dir, open ? `解除按住：${open.summary}` : "解除按住：本来就没按住", new Date(now));
    log(open ? "[autoland] 已解除按住，下一轮恢复自动推。" : "[autoland] 本来就没按住。");
    return 0;
  }
  const until = new Date(now + request.hours * HOUR).toISOString();
  writeFileSync(file, `${JSON.stringify({ at: new Date(now).toISOString(), kind: "manual", summary: `推手按住：${request.reason}`, until, file }, null, 2)}\n`);
  selfcheck(dir, `按住推送到 ${until}：${request.reason}`, new Date(now));
  log(`[autoland] 已按住到 ${until}。到期会提醒推手，不会自动推；提前恢复：pnpm mq:autoland --resume`);
  return 0;
}
