import { readFileSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { writeFileAtomicSync } from "../../../../../../packages/plugin-base/src/host/atomic-write.mjs";
import { normalizeTimers } from "../timers.ts";

export const DATA_FILE = "timers.json";
export const DATA_FORMAT = 1;

function readFrom(path) {
  let text;
  try {
    text = readFileSync(path, "utf8");
  } catch (error) {
    return { timers: null, problem: error, missing: error?.code === "ENOENT", damaged: false };
  }
  try {
    const timers = JSON.parse(text)?.timers;
    if (!Array.isArray(timers)) throw new Error("it has no list of timers");
    return { timers: normalizeTimers(timers) };
  } catch (error) {
    return { timers: null, problem: error, missing: false, damaged: true };
  }
}

export function openTimersFile(file, now = () => Date.now()) {
  const path = fileURLToPath(file);
  const backup = `${path}.bak`;
  let blocked = false;

  function setAside() {
    const kept = `${path}.bad-${now()}`;
    try {
      renameSync(path, kept);
    } catch (error) {
      if (error?.code !== "ENOENT") throw error;
      blocked = false;
      return null;
    }
    blocked = false;
    return kept;
  }

  return {
    load() {
      const main = readFrom(path);
      if (main.timers) return { timers: main.timers };
      const saved = readFrom(backup).timers;
      const result = { timers: saved ?? [], restored: saved !== null, kept: null };
      if (!main.missing && (main.damaged || !saved)) {
        blocked = true;
        try {
          result.kept = setAside();
        } catch {
          result.kept = null;
        }
      }
      return main.missing ? result : { ...result, problem: main.problem };
    },
    save(timers) {
      if (blocked) setAside();
      const text = `${JSON.stringify({ version: DATA_FORMAT, timers })}\n`;
      writeFileAtomicSync(path, text);
      writeFileAtomicSync(backup, text);
    },
  };
}
