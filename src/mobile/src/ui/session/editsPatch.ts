export type PatchOp = "add" | "delete" | "update";
export type PatchFormat = "codex" | "git" | "plain";
export type PatchPart = { path: string; from?: string; op: PatchOp; format: PatchFormat; body: string; truncated: boolean };

export const TRUNCATED_MARK = "\n...[truncated]";
export const EDIT_TEXT_CAP = 4096;

const UPDATE = "*** Update File:";
const ADD = "*** Add File:";
const DELETE = "*** Delete File:";
const MOVE = "*** Move to:";
const GIT = "diff --git a/";

export function endsTruncated(text: string | undefined): boolean {
  return typeof text === "string" && text.endsWith(TRUNCATED_MARK);
}

export function withoutTruncatedMark(text: string): string {
  return text.endsWith(TRUNCATED_MARK) ? text.slice(0, -TRUNCATED_MARK.length) : text;
}

function gitTarget(rest: string): string {
  const inner = rest.length - 3;
  if (inner > 0 && inner % 2 === 0) {
    const half = inner / 2;
    if (rest.startsWith(" b/", half) && rest.slice(0, half) === rest.slice(half + 3)) return rest.slice(0, half).trim();
  }
  const at = rest.indexOf(" b/");
  return at < 0 ? "" : rest.slice(at + 3).trim();
}

function headerOf(line: string): { path: string; op: PatchOp; format: PatchFormat } | null {
  if (line.startsWith("*** ")) {
    if (line.startsWith(UPDATE)) return { path: line.slice(UPDATE.length).trim(), op: "update", format: "codex" };
    if (line.startsWith(ADD)) return { path: line.slice(ADD.length).trim(), op: "add", format: "codex" };
    if (line.startsWith(DELETE)) return { path: line.slice(DELETE.length).trim(), op: "delete", format: "codex" };
    return null;
  }
  if (line.startsWith(GIT)) return { path: gitTarget(line.slice(GIT.length)), op: "update", format: "git" };
  return null;
}

export function splitPatchByFile(rawPatch: string, fallbackPath: string): PatchPart[] {
  const truncated = endsTruncated(rawPatch);
  const patch = withoutTruncatedMark(rawPatch);
  const parts: PatchPart[] = [];
  let start = -1;
  let movable = false;
  const close = (end: number) => {
    if (start >= 0) parts[parts.length - 1].body = patch.slice(start, end);
  };
  let pos = 0;
  while (pos <= patch.length) {
    const next = patch.indexOf("\n", pos);
    const end = next < 0 ? patch.length : next;
    const line = patch.endsWith("\r", end) && end > pos ? patch.slice(pos, end - 1) : patch.slice(pos, end);
    const header = headerOf(line);
    if (header) {
      close(pos);
      start = pos;
      parts.push({ ...header, body: "", truncated: false });
      movable = header.format === "codex" && header.op === "update";
      if (next < 0) break;
      pos = next + 1;
      continue;
    } else if (movable && line.startsWith(MOVE)) {
      const part = parts[parts.length - 1];
      const target = line.slice(MOVE.length).trim();
      if (target && part.format === "codex") {
        part.from = part.path;
        part.path = target;
      }
      movable = false;
    } else {
      movable = false;
    }
    if (next < 0) break;
    pos = next + 1;
  }
  close(patch.length);
  if (parts.length === 0) return fallbackPath ? [{ path: fallbackPath, op: "update", format: "plain", body: patch, truncated }] : [];
  parts[parts.length - 1].truncated = truncated;
  return parts.filter((part) => part.path);
}
