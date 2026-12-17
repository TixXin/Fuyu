export const EDIT_PATH_MAX = 1024;
export const EDIT_KEY_MAX = 8192;
export const EDIT_NAME_SHOWN = 80;
export const EDIT_DIR_SHOWN = 120;

const FSI = String.fromCharCode(0x2068);
const PDI = String.fromCharCode(0x2069);

const HIDDEN_RANGES: readonly (readonly [number, number])[] = [
  [0x00, 0x1f],
  [0x7f, 0xa0],
  [0xad, 0xad],
  [0x34f, 0x34f],
  [0x890, 0x891],
  [0x8e2, 0x8e2],
  [0x600, 0x605],
  [0x61c, 0x61c],
  [0x6dd, 0x6dd],
  [0x70f, 0x70f],
  [0x115f, 0x1160],
  [0x1680, 0x1680],
  [0x17b4, 0x17b5],
  [0x180b, 0x180f],
  [0x2000, 0x200f],
  [0x2028, 0x202f],
  [0x205f, 0x206f],
  [0x2800, 0x2800],
  [0x3000, 0x3000],
  [0x3164, 0x3164],
  [0xd800, 0xf8ff],
  [0xfdd0, 0xfdef],
  [0xfe00, 0xfe0f],
  [0xfeff, 0xfeff],
  [0xffa0, 0xffa0],
  [0xfff0, 0xfffb],
  [0xfffe, 0xffff],
  [0x110bd, 0x110bd],
  [0x110cd, 0x110cd],
  [0x13430, 0x1343f],
  [0x1bca0, 0x1bca3],
  [0x1d173, 0x1d17a],
  [0xe0000, 0xe0fff],
  [0xf0000, 0x10ffff],
];

export function hidden(code: number): boolean {
  for (const [from, to] of HIDDEN_RANGES) if (code >= from && code <= to) return true;
  return false;
}

function cutAt(text: string, end: number): string {
  if (end >= text.length) return text;
  if (end <= 0) return "";
  const code = text.charCodeAt(end - 1);
  return code >= 0xd800 && code <= 0xdbff ? text.slice(0, end - 1) : text.slice(0, end);
}

function startAt(text: string, from: number): string {
  if (from >= text.length) return "";
  const code = text.charCodeAt(from);
  return code >= 0xdc00 && code <= 0xdfff ? text.slice(from + 1) : text.slice(from);
}

export function clipEditPath(raw: unknown): string {
  if (typeof raw !== "string") return "";
  if (raw.length <= EDIT_PATH_MAX) return raw;
  const back = Math.floor(EDIT_PATH_MAX / 2);
  return `${cutAt(raw, EDIT_PATH_MAX - back - 1)}\u2026${startAt(raw, raw.length - back)}`;
}

export function middleTruncate(text: string, max: number): string {
  if (text.length <= max) return text;
  const keep = Math.max(2, max - 1);
  const front = Math.ceil(keep / 2);
  const back = keep - front;
  return `${cutAt(text, front)}…${startAt(text, text.length - back)}`;
}

export const OPEN = "\u27e6";
const CLOSE = "\u27e7";

export function visibleEscape(code: number): string {
  return `${OPEN}U+${code.toString(16).toUpperCase().padStart(4, "0")}${CLOSE}`;
}

export function escapeHidden(text: string): string {
  const points = Array.from(text);
  let tail = points.length;
  while (tail > 0 && points[tail - 1] === " ") tail -= 1;
  let lead = true;
  let out = "";
  points.forEach((point, index) => {
    const code = point.codePointAt(0) ?? 0;
    if (point !== " ") lead = false;
    if (point === OPEN) out += `${OPEN}${OPEN}`;
    else out += hidden(code) || (point === " " && (lead || index >= tail)) ? visibleEscape(code) : point;
  });
  return out;
}

export function editPathKey(raw: unknown): string {
  if (typeof raw !== "string") return "";
  if (raw.length <= EDIT_KEY_MAX) return raw;
  return `${cutAt(raw, EDIT_KEY_MAX)}\u0000${pathId(raw)}`;
}

const WINDOWS_PATH = /^(?:[A-Za-z]:[\\/]|\\\\)/;

export function splitEditPath(path: string): { name: string; dir: string } {
  const normalized = WINDOWS_PATH.test(path) ? path.replace(/\\/g, "/") : path;
  const trimmed = normalized.length > 1 ? normalized.replace(/\/+$/, "") : normalized;
  const index = trimmed.lastIndexOf("/");
  if (index < 0) return { name: trimmed, dir: "" };
  return { name: trimmed.slice(index + 1) || trimmed, dir: trimmed.slice(0, index) };
}

const isolate = (text: string): string => `${FSI}${text}${PDI}`;

const tagged = (text: string, tag: string): string => (tag ? `${text} \u00b7${tag}` : text);

export function pathTag(raw: unknown): string {
  return typeof raw === "string" && raw.length > EDIT_PATH_MAX ? pathId(raw).slice(0, 6) : "";
}

export function fullEditPath(raw: unknown): string {
  return typeof raw === "string" && raw.length > EDIT_PATH_MAX ? cutAt(raw, EDIT_KEY_MAX) : "";
}

export function shownName(name: string, tag = ""): string {
  return isolate(tagged(escapeHidden(middleTruncate(name, EDIT_NAME_SHOWN)), tag));
}

export function shownDir(dir: string): string {
  return isolate(escapeHidden(middleTruncate(dir, EDIT_DIR_SHOWN)));
}

export function shownPath(path: string, tag = ""): string {
  return isolate(tagged(escapeHidden(path), tag));
}

export function spokenPath(path: string, tag = ""): string {
  return tagged(escapeHidden(path), tag);
}

export const EDIT_SPOKEN_PATH_MAX = 120;

export function spokenRow(path: string, name: string, tag = ""): string {
  if (tag || path.length > EDIT_SPOKEN_PATH_MAX) return tagged(escapeHidden(middleTruncate(name, EDIT_NAME_SHOWN)), tag);
  return escapeHidden(path);
}

export function pathId(path: string): string {
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (let index = 0; index < path.length; index += 1) {
    const code = path.charCodeAt(index);
    h1 = Math.imul(h1 ^ code, 2654435761);
    h2 = Math.imul(h2 ^ code, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return `${(h2 >>> 0).toString(16).padStart(8, "0")}${(h1 >>> 0).toString(16).padStart(8, "0")}${path.length.toString(16)}`;
}
