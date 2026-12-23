import { closeSync, fsyncSync, mkdirSync, openSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

export const REREAD_MS = 15_000;

const REFUSED = {
  "zh-CN": "原来保存的内容刚才读不出来，所以这次没有保存，原来的内容没有动。请再试一次。",
  en: "What you saved earlier couldn't be read just now, so this change was not saved and nothing was overwritten. Please try again.",
};

let writeSeq = 0;

export function refusedWrite(locale) {
  return Object.assign(new Error(REFUSED[locale] ?? REFUSED.en), { code: "file-unreadable" });
}

export function storedObject(raw, listKey) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw new Error("it is not an object");
  if (listKey !== undefined && raw[listKey] !== undefined && !Array.isArray(raw[listKey])) throw new Error(`${listKey} is not a list`);
  return raw;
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

function replaceFile(path, text) {
  mkdirSync(dirname(path), { recursive: true });
  const temp = `${path}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    const handle = openSync(temp, "w");
    try {
      writeFileSync(handle, text, "utf8");
      fsyncSync(handle);
    } finally {
      closeSync(handle);
    }
    renameSync(temp, path);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

function writeBackup(path, text) {
  try {
    replaceFile(`${path}.bak`, text);
  } catch {
    return;
  }
}

function setAside(path) {
  const kept = `${path}.bad-${Date.now()}`;
  renameSync(path, kept);
  return kept;
}

export function readOwnFile(path, parse) {
  const main = readOne(path, parse);
  const saved = readOne(`${path}.bak`, parse);
  if (main.state === "ok") {
    if (saved.text !== main.text) writeBackup(path, main.text);
    return { state: "ok", value: main.value, restored: false, kept: null, problem: null };
  }
  let kept = null;
  if (main.state === "damaged") {
    try {
      kept = setAside(path);
    } catch {
      kept = null;
    }
  }
  return { state: main.state, value: saved.value, restored: saved.state === "ok", kept, problem: main.state === "missing" ? null : main.problem };
}

export function writeOwnFile(path, data, { parse, locale }) {
  const { state } = readOne(path, parse);
  if (state === "unreadable") throw refusedWrite(locale);
  if (state === "damaged") setAside(path);
  const text = `${JSON.stringify(data, null, 2)}\n`;
  replaceFile(path, text);
  writeBackup(path, text);
}

export function openOwnFile(path, { parse, locale, every, back }) {
  let waiting = false;
  let stop = null;

  function read() {
    const { state, value, restored, kept, problem } = readOwnFile(path, parse);
    if (problem && !(waiting && state === "unreadable")) {
      console.warn(`could not read ${path}, ${restored ? "using the last good copy" : "starting empty"}${kept ? `; the old file is kept as ${kept}` : ""}: ${problem.message}`);
    }
    waiting = state === "unreadable";
    return { value, fresh: state === "missing" && !restored };
  }

  function readAgain() {
    if (!waiting) return;
    const loaded = read();
    if (waiting) return;
    void stop?.();
    stop = null;
    back(loaded);
  }

  function settle() {
    if (!waiting) return;
    readAgain();
    throw refusedWrite(locale());
  }

  return {
    load() {
      const loaded = read();
      if (waiting) stop ??= every(readAgain, REREAD_MS);
      return loaded;
    },
    waiting: () => waiting,
    save(data) {
      if (waiting) throw refusedWrite(locale());
      writeOwnFile(path, data, { parse, locale: locale() });
    },
    editing: (clients) => (method, handler) =>
      clients.handle(method, (...args) => {
        settle();
        return handler(...args);
      }),
  };
}
