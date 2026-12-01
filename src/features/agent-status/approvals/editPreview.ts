export type DiffLine = { sign: "+" | "-" | "@"; text: string };

export type EditPreview = {
  files: string[];
  added: number;
  removed: number;
  lines: DiffLine[];
};

export const DIFF_PREVIEW_LINES = 80;
const MAX_LINE_CHARS = 240;
const PATCH_START = "*** Begin Patch";
const PATCH_FILE = /^\*\*\* (Add|Update|Delete) File: (.+)$/;

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function str(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function splitLines(text: string): string[] {
  const normalized = text.replace(/\r\n?/g, "\n").replace(/\n$/, "");
  return normalized ? normalized.split("\n") : [];
}

export function clipLine(text: string) {
  return text.length > MAX_LINE_CHARS ? `${text.slice(0, MAX_LINE_CHARS)}…` : text;
}

function hunk(before: string, after: string): DiffLine[] {
  const old = splitLines(before);
  const next = splitLines(after);
  let start = 0;
  while (start < old.length && start < next.length && old[start] === next[start]) start += 1;
  let oldEnd = old.length;
  let nextEnd = next.length;
  while (oldEnd > start && nextEnd > start && old[oldEnd - 1] === next[nextEnd - 1]) {
    oldEnd -= 1;
    nextEnd -= 1;
  }
  return [
    ...old.slice(start, oldEnd).map((text): DiffLine => ({ sign: "-", text })),
    ...next.slice(start, nextEnd).map((text): DiffLine => ({ sign: "+", text })),
  ];
}

function summarize(files: string[], lines: DiffLine[]): EditPreview {
  const added = lines.filter((line) => line.sign === "+").length;
  const removed = lines.filter((line) => line.sign === "-").length;
  return { files, added, removed, lines };
}

function patchText(input: Record<string, unknown>): string | null {
  for (const candidate of [input.patch, input.input, input.command, input.cmd]) {
    const parts = Array.isArray(candidate) ? candidate.filter((part): part is string => typeof part === "string") : [str(candidate)];
    const found = parts.find((part) => part?.includes(PATCH_START));
    if (found) return found.slice(found.indexOf(PATCH_START));
  }
  return null;
}

export function parsePatch(patch: string): EditPreview {
  const files: string[] = [];
  const lines: DiffLine[] = [];
  for (const line of splitLines(patch)) {
    const file = PATCH_FILE.exec(line);
    if (file) {
      files.push(file[2].trim());
      lines.push({ sign: "@", text: file[2].trim() });
    } else if (line.startsWith("***")) {
      continue;
    } else if (line.startsWith("+")) {
      lines.push({ sign: "+", text: line.slice(1) });
    } else if (line.startsWith("-")) {
      lines.push({ sign: "-", text: line.slice(1) });
    }
  }
  return summarize(files, files.length > 1 ? lines : lines.filter((line) => line.sign !== "@"));
}

export function editPreview(toolInput: unknown): EditPreview | null {
  const input = record(toolInput);
  const patch = patchText(input);
  if (patch) return parsePatch(patch);
  const file = str(input.file_path) ?? str(input.notebook_path) ?? str(input.path);
  if (!file) return null;
  if (Array.isArray(input.edits)) {
    const lines = input.edits.flatMap((edit) => {
      const entry = record(edit);
      return hunk(str(entry.old_string) ?? "", str(entry.new_string) ?? "");
    });
    return summarize([file], lines);
  }
  const after = str(input.new_string);
  if (after !== null) return summarize([file], hunk(str(input.old_string) ?? "", after));
  const content = str(input.content) ?? str(input.new_source);
  if (content !== null) return summarize([file], hunk("", content));
  return null;
}

export function diffText(preview: EditPreview): string {
  return preview.lines.map((line) => (line.sign === "@" ? `@@ ${line.text}` : `${line.sign}${line.text}`)).join("\n");
}
