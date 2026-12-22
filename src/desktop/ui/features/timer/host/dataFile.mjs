import { fileURLToPath } from "node:url";
import { isRefusedWrite, readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { normalizeTimers } from "../timers.ts";

export const DATA_FILE = "timers.json";
export const DATA_FORMAT = 1;

function parseTimers(raw) {
  if (!Array.isArray(raw?.timers)) throw new Error("it has no list of timers");
  return normalizeTimers(raw.timers);
}

export function openTimersFile(file, now = () => Date.now()) {
  const path = fileURLToPath(file);
  const known = new Set();
  const know = (timers) => timers.forEach((timer) => known.add(timer.id));
  let waiting = false;
  let unsaved = false;
  let rev = null;
  return {
    load() {
      const { state, value, restored, kept, problem, rev: loadedRev } = readDataFile(path, parseTimers, { now });
      const timers = value ?? [];
      rev = loadedRev;
      know(timers);
      waiting = state === "unreadable";
      return { timers, restored, kept, problem };
    },
    waiting: () => waiting,
    unsaved: () => unsaved && !waiting,
    missed(current) {
      if (!waiting) return null;
      const { state, value, rev: nextRev } = readDataFile(path, parseTimers, { now });
      if (state === "unreadable") return null;
      know(current);
      const missed = (value ?? []).filter((timer) => !known.has(timer.id));
      know(missed);
      waiting = false;
      rev = nextRev;
      return missed;
    },
    save(timers) {
      try {
        rev = writeDataFile(path, `${JSON.stringify({ version: DATA_FORMAT, timers })}\n`, parseTimers, { now, rev });
        know(timers);
        waiting = false;
        unsaved = false;
      } catch (error) {
        unsaved = true;
        if (isRefusedWrite(error)) waiting = true;
        throw error;
      }
    },
  };
}
