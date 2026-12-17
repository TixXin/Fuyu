export type PatchOp = "add" | "delete" | "update";
export type PatchPart = { path: string; op: PatchOp; patch: string; truncated: boolean };

export const TRUNCATED_MARK = "\n...[truncated]";
export const EDIT_TEXT_CAP = 64 * 1024;

const CODEX_HEADER = /^\*\*\* (Update|Add|Delete) File:[ \t]*(.+)$/;
const GIT_HEADER = /^diff --git a\/(.+?) b\/(.+)$/;

export function endsTruncated(text: string | undefined): boolean {
  return typeof text === "string" && text.endsWith(TRUNCATED_MARK);
}

export function withoutTruncatedMark(text: string): string {
  return text.endsWith(TRUNCATED_MARK) ? text.slice(0, -TRUNCATED_MARK.length) : text;
}

function headerOf(line: string): { path: string; op: PatchOp } | null {
  const codex = CODEX_HEADER.exec(line);
  if (codex) {
    const op = codex[1] === "Add" ? "add" : codex[1] === "Delete" ? "delete" : "update";
    return { path: codex[2].trim(), op };
  }
  const git = GIT_HEADER.exec(line);
  if (git) return { path: git[2].trim(), op: "update" };
  return null;
}

export function splitPatchByFile(rawPatch: string, fallbackPath: string): PatchPart[] {
  const truncated = endsTruncated(rawPatch);
  const patch = withoutTruncatedMark(rawPatch.length > EDIT_TEXT_CAP ? rawPatch.slice(0, EDIT_TEXT_CAP) : rawPatch);
  const parts: { path: string; op: PatchOp; lines: string[] }[] = [];
  let current: { path: string; op: PatchOp; lines: string[] } | null = null;
  for (const line of patch.split("\n")) {
    const header = headerOf(line);
    if (header) {
      current = { ...header, lines: [line] };
      parts.push(current);
    } else if (current) {
      current.lines.push(line);
    }
  }
  if (parts.length === 0) return fallbackPath ? [{ path: fallbackPath, op: "update", patch, truncated }] : [];
  return parts.map((part, index) => ({
    path: part.path,
    op: part.op,
    patch: part.lines.join("\n"),
    truncated: truncated && index === parts.length - 1,
  }));
}
