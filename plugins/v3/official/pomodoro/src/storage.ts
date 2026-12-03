import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { normalizeStored, type StoredPomodoro } from "./model.ts";

export function readStored(file: string): StoredPomodoro {
  try {
    return normalizeStored(JSON.parse(readFileSync(file, "utf8")));
  } catch {
    return normalizeStored(null);
  }
}

export function writeStored(file: string, stored: StoredPomodoro) {
  try {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, `${JSON.stringify(stored, null, 2)}\n`, "utf8");
  } catch {}
}
