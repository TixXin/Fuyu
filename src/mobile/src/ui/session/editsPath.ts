export const EDIT_PATH_MAX = 1024;
export const EDIT_NAME_SHOWN = 80;
export const EDIT_DIR_SHOWN = 120;

const FSI = String.fromCharCode(0x2068);
const PDI = String.fromCharCode(0x2069);

const HIDDEN_RANGES: readonly (readonly [number, number])[] = [
  [0x00, 0x1f],
  [0x7f, 0xa0],
  [0xad, 0xad],
  [0x34f, 0x34f],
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
  [0x3000, 0x3000],
  [0x3164, 0x3164],
  [0xfe00, 0xfe0f],
  [0xfeff, 0xfeff],
  [0xffa0, 0xffa0],
  [0xfff9, 0xfffb],
  [0xe0000, 0xe007f],
  [0xe0100, 0xe01ef],
];

function hidden(code: number): boolean {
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
  return typeof raw === "string" ? cutAt(raw, EDIT_PATH_MAX) : "";
}

export function middleTruncate(text: string, max: number): string {
  if (text.length <= max) return text;
  const keep = Math.max(2, max - 1);
  const front = Math.ceil(keep / 2);
  const back = keep - front;
  return `${cutAt(text, front)}…${startAt(text, text.length - back)}`;
}

function visibleEscape(code: number): string {
  return `\\u{${code.toString(16).toUpperCase()}}`;
}

export function escapeHidden(text: string): string {
  let out = "";
  let lead = true;
  const points = Array.from(text);
  let tail = points.length;
  while (tail > 0 && points[tail - 1] === " ") tail -= 1;
  points.forEach((point, index) => {
    const code = point.codePointAt(0) ?? 0;
    if (point !== " ") lead = false;
    out += hidden(code) || (point === " " && (lead || index >= tail)) ? visibleEscape(code) : point;
  });
  return out;
}

export function splitEditPath(path: string): { name: string; dir: string } {
  const normalized = path.replace(/\\/g, "/");
  const trimmed = normalized.length > 1 ? normalized.replace(/\/+$/, "") : normalized;
  const index = trimmed.lastIndexOf("/");
  if (index < 0) return { name: trimmed, dir: "" };
  return { name: trimmed.slice(index + 1) || trimmed, dir: trimmed.slice(0, index) };
}

const isolate = (text: string): string => `${FSI}${text}${PDI}`;

export function shownName(name: string): string {
  return isolate(escapeHidden(middleTruncate(name, EDIT_NAME_SHOWN)));
}

export function shownDir(dir: string): string {
  return isolate(escapeHidden(middleTruncate(dir, EDIT_DIR_SHOWN)));
}

export function shownPath(path: string): string {
  return isolate(escapeHidden(path));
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
