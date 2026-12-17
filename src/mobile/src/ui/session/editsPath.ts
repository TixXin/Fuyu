const UNSAFE_RANGES: readonly (readonly [number, number])[] = [
  [0x00, 0x1f],
  [0x7f, 0x9f],
  [0x200b, 0x200f],
  [0x2028, 0x2029],
  [0x202a, 0x202e],
  [0x2066, 0x2069],
  [0xfeff, 0xfeff],
];

function unsafeCode(code: number): boolean {
  for (const [from, to] of UNSAFE_RANGES) if (code >= from && code <= to) return true;
  return false;
}

function stripUnsafe(text: string): string {
  let out = "";
  for (let index = 0; index < text.length; index += 1) {
    if (!unsafeCode(text.charCodeAt(index))) out += text[index];
  }
  return out;
}

export const EDIT_PATH_MAX = 1024;
export const EDIT_NAME_SHOWN = 80;
export const EDIT_DIR_SHOWN = 120;

function cutAt(text: string, end: number): string {
  if (end <= 0) return "";
  const code = text.charCodeAt(end - 1);
  return code >= 0xd800 && code <= 0xdbff ? text.slice(0, end - 1) : text.slice(0, end);
}

function startAt(text: string, from: number): string {
  if (from >= text.length) return "";
  const code = text.charCodeAt(from);
  return code >= 0xdc00 && code <= 0xdfff ? text.slice(from + 1) : text.slice(from);
}

export function cleanEditPath(raw: unknown): string {
  if (typeof raw !== "string") return "";
  const head = raw.length > EDIT_PATH_MAX * 4 ? raw.slice(0, EDIT_PATH_MAX * 4) : raw;
  return cutAt(stripUnsafe(head).trim(), EDIT_PATH_MAX);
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

export function splitEditPath(path: string): { name: string; dir: string } {
  const normalized = path.replace(/\\/g, "/");
  const trimmed = normalized.length > 1 ? normalized.replace(/\/+$/, "") : normalized;
  const index = trimmed.lastIndexOf("/");
  if (index < 0) return { name: trimmed, dir: "" };
  return { name: trimmed.slice(index + 1) || trimmed, dir: trimmed.slice(0, index) };
}

export function shownName(name: string): string {
  return middleTruncate(name, EDIT_NAME_SHOWN);
}

export function shownDir(dir: string): string {
  return middleTruncate(dir, EDIT_DIR_SHOWN);
}
