import { readFileSync, renameSync } from "node:fs";
import { writeFileAtomicSync } from "./atomic-write.mjs";

const tracked = new Map();
let nextRev = 0;

export const backupPathOf = (path) => `${path}.bak`;
export const isRefusedWrite = (error) => error?.code === "file-unreadable" || error?.code === "file-changed";

function entryOf(path) {
  let entry = tracked.get(path);
  if (!entry) {
    entry = { rev: 0, text: undefined, unread: false, seenAfterUnread: false };
    tracked.set(path, entry);
  }
  return entry;
}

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
  const entry = entryOf(path);
  if (main.state === "unreadable") {
    entry.unread = true;
    entry.seenAfterUnread = false;
    return { state: main.state, value: saved.value, restored: saved.state === "ok", kept: null, problem: main.problem, rev: null };
  }
  const currentText = main.state === "ok" ? main.text : null;
  if (entry.rev === 0 || currentText !== entry.text || (entry.unread && !entry.seenAfterUnread)) {
    entry.rev = ++nextRev;
    entry.text = currentText;
  }
  if (entry.unread) entry.seenAfterUnread = true;
  if (main.state === "ok") {
    if (saved.text !== main.text) writeBackup(path, main.text);
    return { state: "ok", value: main.value, restored: false, kept: null, problem: null, rev: entry.rev };
  }
  let kept = null;
  if (main.state === "damaged") {
    try {
      kept = setAside(path, now);
    } catch {
      kept = null;
    }
  }
  return { state: main.state, value: saved.value, restored: saved.state === "ok", kept, problem: main.state === "missing" ? null : main.problem, rev: entry.rev };
}

export function writeDataFile(path, text, parse, options = {}) {
  const { now = Date.now, rev } = options;
  const hasRev = Object.hasOwn(options, "rev");
  const { state, text: diskText, problem } = readOne(path, parse);
  const entry = entryOf(path);
  const unreadableError = () =>
    Object.assign(new Error(`${path} could not be read, so it is not written over${problem ? `: ${problem.message}` : ""}`), { code: "file-unreadable" });
  if (state === "unreadable") {
    entry.unread = true;
    entry.seenAfterUnread = false;
    throw unreadableError();
  }
  if (hasRev ? rev === null : entry.unread && !entry.seenAfterUnread) throw unreadableError();
  if (hasRev && (rev !== entry.rev || (state === "ok" && diskText !== entry.text))) {
    throw Object.assign(new Error(`${path} was changed since it was read, so it is not written over`), { code: "file-changed" });
  }
  if (state === "damaged") setAside(path, now);
  writeFileAtomicSync(path, text);
  writeBackup(path, text);
  entry.unread = false;
  entry.seenAfterUnread = false;
  entry.text = text;
  entry.rev = ++nextRev;
  return entry.rev;
}

export function describeRestore(path, { restored, kept, problem }) {
  const start = restored ? "using the last good copy" : "starting empty";
  return `could not read ${path}, ${start}${kept ? `; the old file is kept as ${kept}` : ""}: ${problem?.message ?? problem}`;
}
