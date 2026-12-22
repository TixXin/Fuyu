import { readFileSync, renameSync } from "node:fs";
import { writeFileAtomicSync } from "./atomic-write.mjs";

const unread = new Set();

export const backupPathOf = (path) => `${path}.bak`;

function readOne(path, parse) {
  let text;
  try {
    text = readFileSync(path, "utf8");
  } catch (problem) {
    return { state: problem?.code === "ENOENT" ? "missing" : "unreadable", value: null, problem };
  }
  try {
    return { state: "ok", text, value: parse(JSON.parse(text)), problem: null };
  } catch (problem) {
    return { state: "damaged", value: null, problem };
  }
}

function setAside(path, now) {
  const kept = `${path}.bad-${now()}`;
  try {
    renameSync(path, kept);
    return kept;
  } catch (error) {
    if (error?.code === "ENOENT") return null;
    throw error;
  }
}

function writeBackup(path, text) {
  try {
    writeFileAtomicSync(backupPathOf(path), text);
  } catch {
    return;
  }
}

export function readDataFile(path, parse, { now = Date.now } = {}) {
  const main = readOne(path, parse);
  const saved = readOne(backupPathOf(path), parse);
  if (main.state === "unreadable") unread.add(path);
  else unread.delete(path);
  if (main.state === "ok") {
    if (saved.text !== main.text) writeBackup(path, main.text);
    return { state: "ok", value: main.value, restored: false, kept: null, problem: null };
  }
  let kept = null;
  if (main.state === "damaged") {
    try {
      kept = setAside(path, now);
    } catch {
      kept = null;
    }
  }
  return { state: main.state, value: saved.value, restored: saved.state === "ok", kept, problem: main.state === "missing" ? null : main.problem };
}

export function writeDataFile(path, text, parse, { now = Date.now } = {}) {
  const { state, problem } = readOne(path, parse);
  if (state === "unreadable" || unread.has(path)) {
    throw Object.assign(new Error(`${path} could not be read, so it is not written over${problem ? `: ${problem.message}` : ""}`), { code: "file-unreadable" });
  }
  if (state === "damaged") setAside(path, now);
  writeFileAtomicSync(path, text);
  writeBackup(path, text);
}

export function describeRestore(path, { restored, kept, problem }) {
  const start = restored ? "using the last good copy" : "starting empty";
  return `could not read ${path}, ${start}${kept ? `; the old file is kept as ${kept}` : ""}: ${problem?.message ?? problem}`;
}
