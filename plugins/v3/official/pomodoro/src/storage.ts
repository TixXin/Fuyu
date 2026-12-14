import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { normalizeStored, type StoredPomodoro } from "./model.ts";

let writeSeq = 0;

export function readStored(file: string): StoredPomodoro {
  try {
    return normalizeStored(JSON.parse(readFileSync(file, "utf8")));
  } catch {
    return normalizeStored(null);
  }
}

export function writeStoredStrict(file: string, stored: StoredPomodoro) {
  mkdirSync(dirname(file), { recursive: true });
  const temp = `${file}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(stored, null, 2)}\n`, "utf8");
    renameSync(temp, file);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

export function writeStored(file: string, stored: StoredPomodoro) {
  try {
    writeStoredStrict(file, stored);
  } catch {
    void 0;
  }
}
