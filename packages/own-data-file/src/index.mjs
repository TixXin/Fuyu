import { closeSync, fsyncSync, mkdirSync, openSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname } from "node:path";

export const REREAD_MS = 15_000;
export const SETTLE_MS = 500;
export const LONGEST_WAIT_MS = 2_000;

const RETRY_WAITS = [50, 100, 150];
const HELD = new Set(["EPERM", "EACCES", "EBUSY"]);

const REFUSED = {
  "zh-CN": "原来保存的内容刚才读不出来，所以这次没有保存，原来的内容没有动。请再试一次。",
  en: "What you saved earlier couldn't be read just now, so this change was not saved and nothing was overwritten. Please try again.",
};
const NOT_SAVED = {
  "zh-CN": "这次没有保存，原来的内容没有动：文件正被别的程序占用，或者写不进磁盘。请稍后再试。",
  en: "This change was not saved and nothing was overwritten: another program is using the file, or the disk can't be written. Please try again later.",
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

function moveFile(from, to) {
  for (let tries = 0; ; tries += 1) {
    try {
      renameSync(from, to);
      return;
    } catch (error) {
      if (!HELD.has(error?.code) || tries >= RETRY_WAITS.length) throw error;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, RETRY_WAITS[tries]);
    }
  }
}

export function replaceFile(path, text, durable) {
  mkdirSync(dirname(path), { recursive: true });
  const temp = `${path}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    const handle = openSync(temp, "w");
    try {
      writeFileSync(handle, text, "utf8");
      if (durable) fsyncSync(handle);
    } finally {
      closeSync(handle);
    }
    moveFile(temp, path);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

function writeQuietly(path, text, durable) {
  try {
    replaceFile(path, text, durable);
  } catch {
    return;
  }
}

function setAside(path) {
  const kept = `${path}.bad-${Date.now()}`;
  moveFile(path, kept);
  return kept;
}

function keepsDamaged(path) {
  try {
    return readdirSync(dirname(path)).some((name) => name.startsWith(`${basename(path)}.bad-`));
  } catch (problem) {
    return problem?.code !== "ENOENT";
  }
}

export function readOwnFile(path, parse) {
  const main = readOne(path, parse);
  const saved = readOne(`${path}.bak`, parse);
  if (main.state === "ok") {
    if (saved.text !== main.text) writeQuietly(`${path}.bak`, main.text, false);
    return { state: "ok", value: main.value, restored: false, fresh: false, kept: null, problem: null };
  }
  const restored = saved.state === "ok";
  let kept = null;
  if (main.state === "damaged") {
    try {
      kept = setAside(path);
    } catch {
      kept = null;
    }
  }
  if (restored && (kept || main.state === "missing")) writeQuietly(path, saved.text, true);
  const state = saved.state === "unreadable" ? "unreadable" : main.state;
  return {
    state,
    value: saved.value,
    restored,
    fresh: state === "missing" && saved.state === "missing" && !keepsDamaged(path),
    kept,
    problem: main.state === "missing" ? (state === "unreadable" ? saved.problem : null) : main.problem,
  };
}

export function writeOwnFile(path, data, { parse, locale, light = false }) {
  const { state } = readOne(path, parse);
  if (state === "unreadable") throw refusedWrite(locale);
  const text = `${JSON.stringify(data, null, 2)}\n`;
  try {
    if (state === "damaged") setAside(path);
    replaceFile(path, text, !light);
  } catch (cause) {
    throw Object.assign(new Error(NOT_SAVED[locale] ?? NOT_SAVED.en, { cause }), { code: "file-not-saved" });
  }
  if (!light) writeQuietly(`${path}.bak`, text, false);
}

const replacesList = (params) => Boolean(params) && typeof params === "object" && Object.values(params).some(Array.isArray);

export function openOwnFile(path, { parse, locale, every, later, back }) {
  let waiting = false;
  let stop = null;
  let soon = null;

  function read() {
    const { state, value, restored, fresh, kept, problem } = readOwnFile(path, parse);
    if (problem && !(waiting && state === "unreadable")) {
      console.warn(`could not read ${path}, ${restored ? "using the last good copy" : "starting empty"}${kept ? `; the old file is kept as ${kept}` : ""}: ${problem.message}`);
    }
    waiting = state === "unreadable";
    return { value, fresh };
  }

  function readAgain() {
    if (!waiting) return;
    const loaded = read();
    if (waiting) return;
    void stop?.();
    stop = null;
    back(loaded);
  }

  function save(data, light = false) {
    if (waiting) throw refusedWrite(locale());
    writeOwnFile(path, data, { parse, locale: locale(), light });
  }

  function flush() {
    if (!soon) return;
    const { data, cancel, cancelLongest, resolve, reject } = soon;
    soon = null;
    void cancel();
    void cancelLongest();
    try {
      save(data);
      resolve();
    } catch (error) {
      reject(error);
    }
  }

  return {
    load() {
      const loaded = read();
      if (waiting) stop ??= every(readAgain, REREAD_MS);
      return loaded;
    },
    waiting: () => waiting,
    save: (data) => save(data),
    saveLight: (data) => save(data, true),
    saveSoon(data) {
      if (soon) void soon.cancel();
      else {
        soon = { cancelLongest: later(flush, LONGEST_WAIT_MS) };
        soon.done = new Promise((resolve, reject) => Object.assign(soon, { resolve, reject }));
      }
      soon.data = data;
      soon.cancel = later(flush, SETTLE_MS);
      return soon.done;
    },
    flush,
    editing: (clients) => (method, handler, { whole } = {}) =>
      clients.handle(method, (...args) => {
        if (waiting) {
          readAgain();
          if (waiting || (whole ?? replacesList(args[0]))) throw refusedWrite(locale());
        }
        return handler(...args);
      }),
  };
}
