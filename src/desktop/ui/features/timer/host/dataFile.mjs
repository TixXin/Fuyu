import { fileURLToPath } from "node:url";
import { readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { normalizeTimers } from "../timers.ts";

export const DATA_FILE = "timers.json";
export const DATA_FORMAT = 1;

function parseTimers(raw) {
  if (!Array.isArray(raw?.timers)) throw new Error("it has no list of timers");
  return normalizeTimers(raw.timers);
}

export function openTimersFile(file, now = () => Date.now()) {
  const path = fileURLToPath(file);
  let known = null;
  return {
    load() {
      const { state, value, restored, kept, problem } = readDataFile(path, parseTimers, { now });
      const timers = value ?? [];
      if (state === "unreadable") known = new Set(timers.map((timer) => timer.id));
      return { timers, restored, kept, problem };
    },
    waiting: () => known !== null,
    missed(current) {
      if (known === null) return null;
      const { state, value } = readDataFile(path, parseTimers, { now });
      if (state === "unreadable") return null;
      const seen = new Set([...known, ...current.map((timer) => timer.id)]);
      known = null;
      return (value ?? []).filter((timer) => !seen.has(timer.id));
    },
    save(timers) {
      writeDataFile(path, `${JSON.stringify({ version: DATA_FORMAT, timers })}\n`, parseTimers, { now });
    },
  };
}
