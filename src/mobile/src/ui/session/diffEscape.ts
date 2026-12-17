import { hidden, OPEN, visibleEscape } from "./editsPath.ts";

export const DIFF_LINE_MAX = 4000;

function plain(line: string): boolean {
  for (let index = 0; index < line.length; index += 1) {
    const code = line.charCodeAt(index);
    if (code === 0x09) continue;
    if (code < 0x20 || code > 0x7e) return false;
  }
  return true;
}

export function escapeDiffLine(raw: string): string {
  let line = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
  let cut = false;
  if (line.length > DIFF_LINE_MAX) {
    const end = line.charCodeAt(DIFF_LINE_MAX - 1);
    line = line.slice(0, end >= 0xd800 && end <= 0xdbff ? DIFF_LINE_MAX - 1 : DIFF_LINE_MAX);
    cut = true;
  }
  if (!cut && plain(line)) return line;
  let out = "";
  for (const point of line) {
    const code = point.codePointAt(0) ?? 0;
    if (point === OPEN) out += `${OPEN}${OPEN}`;
    else out += code !== 0x09 && hidden(code) ? visibleEscape(code) : point;
  }
  return cut ? `${out}…` : out;
}
