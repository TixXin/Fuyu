import { copyFileSync, readFileSync, renameSync, rmSync } from "node:fs";
import { writeFileAtomicSync } from "./atomic-write.mjs";
import { backupPathOf } from "./data-file.mjs";
import { serviceError } from "./services.mjs";

export const FILE_UNREADABLE = "file-unreadable";
export const FILE_DAMAGED = "file-damaged";

const WRITE_TRIES = 3;

function look(path, parse) {
  let text = null;
  try {
    text = readFileSync(path, "utf8");
  } catch (problem) {
    return { state: problem?.code === "ENOENT" ? "missing" : "unreadable", text, value: null, problem };
  }
  try {
    return { state: "ok", text, value: parse(JSON.parse(text)), problem: null };
  } catch (problem) {
    return { state: "damaged", text, value: null, problem };
  }
}

function refusal(path, { state, problem }) {
  const detail = problem?.message ?? problem;
  return state === "damaged"
    ? serviceError(FILE_DAMAGED, `${path} is damaged and there is no good copy, so it was left as it is: ${detail}`)
    : serviceError(FILE_UNREADABLE, `${path} could not be read right now, so nothing was changed: ${detail}`);
}

const keptPathOf = (path) => `${path}.bad-${Date.now()}`;

function saveBackup(path, text) {
  const backup = backupPathOf(path);
  try {
    writeFileAtomicSync(backup, text);
  } catch {
    rmSync(backup, { force: true });
  }
}

export function loadPluginData(path, parse, { owned }) {
  const main = look(path, parse);
  if (main.state === "ok" || main.state === "missing") return { ...main, restored: false };
  const saved = owned ? look(backupPathOf(path), parse) : null;
  if (saved?.state !== "ok") throw refusal(path, main);
  return { ...main, value: saved.value, restored: true };
}

export function removePluginData(path, parse, { owned }) {
  const main = look(path, parse);
  if (main.state === "unreadable" || (main.state === "damaged" && !owned)) throw refusal(path, main);
  if (owned) rmSync(backupPathOf(path), { force: true });
  if (main.state === "damaged") renameSync(path, keptPathOf(path));
  else rmSync(path, { force: true });
}

export function updatePluginData(path, parse, { owned, build }) {
  for (let tries = 1; ; tries += 1) {
    const loaded = loadPluginData(path, parse, { owned });
    if (loaded.state === "unreadable") throw refusal(path, loaded);
    const text = build(loaded.value);
    if (text === undefined) return;
    const now = look(path, parse);
    if (now.state === "unreadable") throw refusal(path, now);
    if (now.text !== loaded.text) {
      if (tries < WRITE_TRIES) continue;
      throw serviceError("file-changed", `${path} keeps changing, so it was not written over`);
    }
    if (text === null) return void removePluginData(path, parse, { owned });
    if (now.state === "damaged") copyFileSync(path, keptPathOf(path));
    writeFileAtomicSync(path, text);
    if (owned) saveBackup(path, text);
    return;
  }
}
