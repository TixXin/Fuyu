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
  return {
    load() {
      const { value, restored, kept, problem } = readDataFile(path, parseTimers, { now });
      return { timers: value ?? [], restored, kept, problem };
    },
    save(timers) {
      writeDataFile(path, `${JSON.stringify({ version: DATA_FORMAT, timers })}\n`, parseTimers, { now });
    },
  };
}
