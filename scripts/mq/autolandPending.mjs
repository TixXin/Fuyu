import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import path from "node:path";

export const WAKE_STATE_FILE = "wake-state.json";
const PUSH_AFTER_MISSES = 3;
const PUSH_AFTER_MS = 28 * 60_000;

const text = (value) => (typeof value === "string" ? value : null);

function pendingEntry(value) {
  if (!text(value?.file) || path.basename(value.file) !== value.file) return null;
  const entry = {
    file: value.file,
    at: text(value.at),
    batch: text(value.batch),
    summary: text(value.summary) ?? "",
    alert: text(value.alert),
    review: text(value.review),
    since: text(value.since),
    misses: Number.isInteger(value.misses) ? value.misses : 0,
    pushedAt: text(value.pushedAt),
  };
  return entry.alert || entry.review ? entry : null;
}

export function readWakeState(dir) {
  try {
    const state = JSON.parse(readFileSync(path.join(dir, WAKE_STATE_FILE), "utf8"));
    const login = text(state?.login?.since) ? { since: state.login.since, reason: text(state.login.reason), pushedAt: text(state.login.pushedAt) } : null;
    return { login, pending: Array.isArray(state?.pending) ? state.pending.map(pendingEntry).filter(Boolean) : [] };
  } catch {
    return { login: null, pending: [] };
  }
}

export function writeWakeState(dir, state) {
  mkdirSync(dir, { recursive: true });
  const file = path.join(dir, WAKE_STATE_FILE);
  writeFileSync(`${file}.tmp`, `${JSON.stringify(state, null, 2)}\n`);
  renameSync(`${file}.tmp`, file);
}

export function rememberWake(dir, message, summary, ref) {
  const state = readWakeState(dir);
  const batch = ref.batch ?? null;
  const old = state.pending.find((entry) => entry.file === ref.file && entry.batch === batch);
  const entry = {
    file: ref.file,
    at: ref.at ?? null,
    batch,
    summary,
    alert: ref.review ? old?.alert ?? null : message,
    review: ref.review ? message : null,
    since: old?.since ?? null,
    misses: old?.misses ?? 0,
    pushedAt: old?.pushedAt ?? null,
  };
  writeWakeState(dir, { ...state, pending: [...state.pending.filter((item) => item.file !== ref.file), entry] });
  return entry;
}

export function pendingMessage(entry) {
  return [entry.alert, entry.review].filter(Boolean).join("\n\n");
}

export function pushDue(entry, now) {
  return entry.misses >= PUSH_AFTER_MISSES && now.getTime() - Date.parse(entry.since) >= PUSH_AFTER_MS;
}

function openAlertAt(dir, file) {
  let raw = "";
  try {
    raw = readFileSync(path.join(dir, file), "utf8");
  } catch {
    return null;
  }
  try {
    return text(JSON.parse(raw)?.at) ?? "unknown";
  } catch {
    return "unknown";
  }
}

export function dropHandled(dir, landed = () => false) {
  const state = readWakeState(dir);
  const pending = state.pending.filter((entry) => openAlertAt(dir, entry.file) === entry.at && !(entry.batch && landed(entry.batch)));
  if (pending.length !== state.pending.length) writeWakeState(dir, { ...state, pending });
  return pending;
}
