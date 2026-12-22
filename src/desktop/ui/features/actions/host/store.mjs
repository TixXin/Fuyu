import { lstat, mkdir, readdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { describeRestore, readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { ACTION_SUFFIX, checkActionText } from "../../../../../../packages/plugin-market/src/actions/index.mjs";

export const ACTIONS_DIR = "actions";
export const STATE_FILE = "state.json";
export const STALE_TEMP_MAX_AGE_MS = 60 * 60 * 1000;

let writeSeq = 0;

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function tempPatternFor(baseName) {
  return new RegExp(`^${escapeRegExp(baseName)}\\.\\d+(?:\\.\\d+)?\\.tmp$`);
}

function suffixTempPatternFor(suffix) {
  return new RegExp(`^.+${escapeRegExp(suffix)}\\.\\d+(?:\\.\\d+)?\\.tmp$`);
}

export async function pruneStaleTempFiles(dir, pattern, { maxAgeMs = STALE_TEMP_MAX_AGE_MS, now = Date.now } = {}) {
  let names;
  try {
    names = await readdir(dir);
  } catch {
    return 0;
  }
  const cutoff = now() - maxAgeMs;
  let removed = 0;
  for (const name of names) {
    if (!pattern.test(name)) continue;
    const candidate = join(dir, name);
    try {
      const stat = await lstat(candidate);
      if (!stat.isFile() || stat.mtimeMs >= cutoff) continue;
      await rm(candidate, { force: true });
      removed += 1;
    } catch {
      continue;
    }
  }
  return removed;
}

export function actionError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function fileNameOf(id) {
  return `${id.replace(/\//g, "~")}${ACTION_SUFFIX}`;
}

function isActionFile(file) {
  return file.toLowerCase().endsWith(ACTION_SUFFIX);
}

export function idOfFile(file) {
  return isActionFile(file) ? file.slice(0, -ACTION_SUFFIX.length).replace(/~/g, "/") : null;
}

export async function writeAtomic(file, text) {
  const temp = `${file}.${process.pid}.${++writeSeq}.tmp`;
  try {
    await writeFile(temp, text);
    await rename(temp, file);
  } catch (error) {
    await rm(temp, { force: true }).catch(() => undefined);
    throw error;
  }
}

export function serialize(doc) {
  return `${JSON.stringify(doc, null, 2)}\n`;
}

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function parseState(raw) {
  if (!isObject(raw)) throw new Error("it is not an object");
  const part = (name) => (isObject(raw[name]) ? raw[name] : {});
  return { version: 1, confirmed: part("confirmed"), params: part("params"), disabled: part("disabled"), imported: part("imported"), revoked: part("revoked"), pluginSaved: part("pluginSaved"), owners: part("owners") };
}

export function createActionStore(dataDir, { log = () => {}, now = Date.now } = {}) {
  const dir = join(dataDir, ACTIONS_DIR);
  const stateFile = join(dataDir, STATE_FILE);
  let stateRev = null;

  const readAll = async () => {
    let names;
    try {
      names = await readdir(dir);
    } catch (error) {
      if (error?.code === "ENOENT") return { actions: [], broken: [] };
      throw error;
    }
    const actions = [];
    const broken = [];
    const seen = new Set();
    for (const file of names.filter(isActionFile).sort()) {
      let text;
      try {
        text = await readFile(join(dir, file), "utf8");
      } catch (error) {
        broken.push({ file, id: idOfFile(file), errors: [{ path: "", message: `could not be read: ${error?.message ?? error}` }] });
        continue;
      }
      const check = checkActionText(text.replace(/^﻿/, ""));
      if (!check.ok) {
        broken.push({ file, id: idOfFile(file), errors: check.errors });
        continue;
      }
      const doc = JSON.parse(text.replace(/^﻿/, ""));
      if (fileNameOf(doc.id) !== file || seen.has(doc.id)) {
        broken.push({ file, id: idOfFile(file), errors: [{ path: "id", message: `does not match the file name, which should be ${fileNameOf(doc.id)}` }] });
        continue;
      }
      seen.add(doc.id);
      actions.push({ doc, summary: check.summary });
    }
    return { actions, broken };
  };

  const save = async (doc) => {
    let text;
    try {
      text = serialize(doc);
    } catch {
      throw actionError("bad-params", "actions/v1.save needs { doc } that is plain JSON");
    }
    const check = checkActionText(text);
    if (!check.ok) throw actionError("invalid", `the action is not valid: ${check.errors.map((error) => `${error.path || "(file)"} ${error.message}`).join("; ")}`, { errors: check.errors });
    await mkdir(dir, { recursive: true });
    await writeAtomic(join(dir, fileNameOf(doc.id)), text);
    return { doc: JSON.parse(text), summary: check.summary };
  };

  const remove = async (id, broken = []) => {
    const named = broken.find((item) => item.id === id) ?? broken.find((item) => item.id?.toLowerCase() === id.toLowerCase());
    const file = named?.file ?? fileNameOf(id);
    try {
      await rm(join(dir, file));
      return file;
    } catch (error) {
      if (error?.code === "ENOENT") return null;
      throw error;
    }
  };

  const readState = async () => {
    const found = readDataFile(stateFile, parseState, { now });
    stateRev = found.rev;
    if (found.state === "unreadable") {
      log(`could not read ${stateFile}: ${found.problem?.message ?? found.problem}`);
      throw actionError("state-unreadable", "the saved choices about actions cannot be read right now, so nothing was changed");
    }
    if (found.problem) log(describeRestore(stateFile, found));
    return found.value ?? parseState({});
  };

  const writeState = async (state) => {
    await mkdir(dataDir, { recursive: true });
    stateRev = writeDataFile(stateFile, serialize(state), parseState, { now, rev: stateRev });
  };

  const pruneTemps = async (options) => {
    const a = await pruneStaleTempFiles(dataDir, tempPatternFor(STATE_FILE), options);
    const b = await pruneStaleTempFiles(dir, suffixTempPatternFor(ACTION_SUFFIX), options);
    return a + b;
  };

  return { dir, readAll, save, remove, readState, writeState, pruneTemps };
}
