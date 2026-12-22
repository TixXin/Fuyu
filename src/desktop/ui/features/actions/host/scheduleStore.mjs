import { join } from "node:path";
import { isRefusedWrite, readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { validateScheduleInput } from "../schedule.ts";
import { serialize } from "./store.mjs";

export const SCHEDULES_FILE = "schedules.json";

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

export function createScheduleStore(dataDir, now = Date.now) {
  const file = join(dataDir, SCHEDULES_FILE);
  let rev = null;
  const known = new Set();
  const know = (schedules) => (schedules ?? []).forEach((item) => known.add(item.id));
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
  const save = (snapshot, take) => {
    try {
      write(snapshot());
    } catch (error) {
      if (!take || !isRefusedWrite(error)) throw error;
      const before = new Set(known);
      const found = read();
      if (found.state === "unreadable") throw error;
      take((found.value?.schedules ?? []).filter((item) => !before.has(item.id)));
      write(snapshot());
    }
  };
  return { file, read, save };
}
