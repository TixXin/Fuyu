import { join } from "node:path";
import { isRefusedWrite, readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { validateScheduleInput } from "../schedule.ts";
import { actionError, serialize } from "./store.mjs";

export const SCHEDULES_FILE = "schedules.json";
const OFF_BY = new Set(["run", "user", "missed"]);

function normalizeLastRun(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  if (typeof raw.at !== "number" || !Number.isFinite(raw.at)) return null;
  const state = raw.state === "done" || raw.state === "failed" || raw.state === "canceled" || raw.state === "blocked" ? raw.state : "failed";
  const scheduledAt = typeof raw.scheduledAt === "number" && Number.isFinite(raw.scheduledAt) ? raw.scheduledAt : null;
  return {
    at: raw.at,
    scheduledAt,
    state,
    error: typeof raw.error === "string" ? raw.error : null,
    ...(typeof raw.code === "string" ? { code: raw.code } : {}),
    catchUp: raw.catchUp === true,
  };
}

function normalizeStoredSchedule(raw) {
  const checked = validateScheduleInput(raw);
  if (!checked.ok || !checked.value.id) return null;
  const now = Date.now();
  const createdAt = typeof raw.createdAt === "number" && Number.isFinite(raw.createdAt) ? raw.createdAt : now;
  const updatedAt = typeof raw.updatedAt === "number" && Number.isFinite(raw.updatedAt) ? raw.updatedAt : createdAt;
  return {
    ...checked.value,
    id: checked.value.id,
    ...(!checked.value.enabled && OFF_BY.has(raw.offBy) ? { offBy: raw.offBy } : {}),
    createdAt,
    updatedAt,
    lastRun: normalizeLastRun(raw.lastRun),
  };
}

function parseSchedules(raw) {
  if (!Array.isArray(raw?.schedules)) throw new Error("it has no list of schedules");
  return {
    version: 1,
    lastTickAt: typeof raw.lastTickAt === "number" && Number.isFinite(raw.lastTickAt) ? raw.lastTickAt : null,
    schedules: raw.schedules.map(normalizeStoredSchedule).filter(Boolean),
  };
}

export const schedulesUnreadable = () => actionError("schedules-unreadable", "the saved schedules could not be read, so nothing was changed; try again in a minute");

const printsOf = (schedules) => new Map((schedules ?? []).map((item) => [item.id, JSON.stringify(normalizeStoredSchedule(item))]));

export function createScheduleStore(dataDir, { now = Date.now, log = () => {} } = {}) {
  const file = join(dataDir, SCHEDULES_FILE);
  let rev = null;
  const known = new Set();
  let last = new Map();
  const know = (schedules) => {
    last = printsOf(schedules);
    for (const id of last.keys()) known.add(id);
  };
  const read = () => {
    const found = readDataFile(file, parseSchedules, { now });
    if (found.state === "unreadable") return found;
    rev = found.rev;
    know(found.value?.schedules);
    return found;
  };
  const write = (data) => {
    rev = writeDataFile(file, serialize({ version: 1, lastTickAt: data.lastTickAt ?? null, schedules: data.schedules }), parseSchedules, { now, rev });
    know(data.schedules);
  };
  const merge = (snapshot, take) => {
    const before = new Set(known);
    const seen = last;
    const found = read();
    if (found.state === "unreadable") throw schedulesUnreadable();
    const theirs = printsOf(found.value?.schedules);
    const mine = printsOf(snapshot().schedules);
    const dropped = [...before].filter((id) => theirs.get(id) !== seen.get(id) && theirs.get(id) !== mine.get(id));
    if (found.state === "ok" && dropped.length > 0) log(`another program changed ${file}; what it added is kept, its changes to ${dropped.join(", ")} are not`);
    take((found.value?.schedules ?? []).filter((item) => !before.has(item.id)));
  };
  const save = (snapshot, take) => {
    try {
      try {
        write(snapshot());
      } catch (error) {
        if (!take || !isRefusedWrite(error)) throw error;
        merge(snapshot, take);
        write(snapshot());
      }
    } catch (error) {
      throw error?.code === "file-unreadable" ? schedulesUnreadable() : error;
    }
  };
  return { file, read, save };
}
