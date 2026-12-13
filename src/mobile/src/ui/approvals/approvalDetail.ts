import type { DiffLine } from "../session/diffView.ts";
import { visible } from "./visibleText.ts";

export type DetailField = { key: string; value: string; risky: boolean };
export type DetailKind = "command" | "edit" | "write" | "patch" | "params";
export type ApprovalDetail = {
  kind: DetailKind;
  path: string | null;
  main: string | null;
  diff: DiffLine[] | null;
  fields: DetailField[];
  truncated: boolean;
  invisible: boolean;
};

type Rec = Record<string, unknown>;

const COMMAND = /^(bash|shell|exec_command|run_shell_command|local_shell|run_terminal_cmd|execute_command|terminal|powershell)$/i;
const EDIT = /^(edit|str_replace|str_replace_editor|str_replace_based_edit_tool|replace|edit_file|search_replace)$/i;
const MULTI = /^multi_?edit$/i;
const NOTEBOOK = /^notebook_?edit$/i;
const WRITE = /^(write|write_file|create_file|writefile)$/i;
const PATCH = /^(apply_patch|patch|applypatch)$/i;
const PATH_KEYS = ["file_path", "filePath", "path", "target_file", "notebook_path", "file", "filename"];
const OLD_KEYS = ["old_string", "oldString", "old_str"];
const NEW_KEYS = ["new_string", "newString", "new_str"];
const CONTENT_KEYS = ["content", "file_text", "contents", "new_source", "text"];
const PATCH_KEYS = ["patch", "input", "diff", "command"];
const TRUNCATED_KEYS = ["truncated", "_truncated", "__truncated", "isTruncated", "inputTruncated", "toolInputTruncated"];
const TRUNCATED_TAIL = /(\[\s*(\.\.\.|…)?\s*truncated[^\]\n]*\]|<truncated[^>\n]*>|\(\s*(\.\.\.|…)?\s*truncated[^)\n]*\)|(\.\.\.|…)\s*truncated)\s*$/i;
const RISKY = /(sandbox|dangerous|unsafe|bypass|escalat|privilege|sudo|elevat|background|timeout|yolo|permission|approval|trust|force|env|cwd|workdir|working_?dir|directory)/i;
const PATCH_FILE = /^\*\*\* (?:(?:Add|Update|Delete) File|Move to): (.+)$/;

function isRec(value: unknown): value is Rec {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

function asRecord(input: unknown): Rec | null {
  if (isRec(input)) return input;
  if (typeof input !== "string") return null;
  try {
    const value: unknown = JSON.parse(input);
    return isRec(value) ? value : null;
  } catch {
    return null;
  }
}

function text(value: unknown): string {
  if (typeof value === "string") return value;
  if (value === undefined) return "undefined";
  return JSON.stringify(value, null, 2) ?? String(value);
}

function argv(value: unknown[]): string {
  return value.map((part) => (typeof part === "string" && part && !/[\s"'\\$`;&|<>()]/.test(part) ? part : JSON.stringify(part))).join(" ");
}

function hasTruncation(record: Rec | null, raw: unknown, meta: unknown): boolean {
  for (const source of [record, isRec(meta) ? meta : null]) {
    if (source && TRUNCATED_KEYS.some((key) => source[key] === true || source[key] === "true")) return true;
  }
  if (typeof raw === "string" && TRUNCATED_TAIL.test(raw)) return true;
  return !!record && Object.values(record).some((value) => typeof value === "string" && TRUNCATED_TAIL.test(value));
}

class Builder {
  used = new Set<string>();
  invisible = false;
  readonly record: Rec;
  constructor(record: Rec) {
    this.record = record;
  }

  show(raw: string): string {
    const out = visible(raw);
    if (out.changed) this.invisible = true;
    return out.text;
  }

  take(keys: string[]): string | null {
    for (const key of keys) {
      const value = this.record[key];
      if (typeof value === "string" && !this.used.has(key)) {
        this.used.add(key);
        return value;
      }
    }
    return null;
  }

  lines(sign: DiffLine["sign"], raw: string): DiffLine[] {
    return raw ? this.show(raw).split("\n").map((line) => ({ sign, line })) : [];
  }

  field(key: string, value: unknown): DetailField {
    return { key: this.show(key), value: this.show(text(value)), risky: RISKY.test(key) };
  }

  rest(extra: DetailField[] = []): DetailField[] {
    const fields = [...extra, ...Object.entries(this.record).filter(([key]) => !this.used.has(key)).map(([key, value]) => this.field(key, value))];
    return [...fields.filter((item) => item.risky), ...fields.filter((item) => !item.risky)];
  }
}

function patchLines(builder: Builder, patch: string): { diff: DiffLine[]; files: string[] } {
  const diff: DiffLine[] = [];
  const files: string[] = [];
  for (const raw of builder.show(patch).split("\n")) {
    const file = PATCH_FILE.exec(raw)?.[1];
    if (file) files.push(file.trim());
    if (raw.startsWith("+++ ") || raw.startsWith("--- ")) diff.push({ sign: " ", line: raw });
    else if (raw.startsWith("+") || raw.startsWith("-")) diff.push({ sign: raw[0] as "+" | "-", line: raw.slice(1) });
    else if (raw.startsWith(" ")) diff.push({ sign: " ", line: raw.slice(1) });
    else diff.push({ sign: " ", line: raw });
  }
  return { diff, files };
}

function patchText(builder: Builder): string | null {
  const command = builder.record.command;
  if (Array.isArray(command) && command[0] === "apply_patch" && typeof command[1] === "string" && command.length === 2) {
    builder.used.add("command");
    return command[1];
  }
  return builder.take(PATCH_KEYS);
}

function editLike(builder: Builder, name: string): Omit<ApprovalDetail, "truncated" | "invisible"> | null {
  if (PATCH.test(name)) {
    const path = builder.take(PATH_KEYS);
    const patch = patchText(builder);
    if (patch === null) return null;
    const { diff, files } = patchLines(builder, patch);
    const where = path !== null ? builder.show(path) : files.length ? files.join("\n") : null;
    return { kind: "patch", path: where, main: null, diff, fields: builder.rest() };
  }
  if (MULTI.test(name)) {
    const edits = builder.record.edits;
    if (!Array.isArray(edits) || !edits.every(isRec)) return null;
    const path = builder.take(PATH_KEYS);
    builder.used.add("edits");
    const diff: DiffLine[] = [];
    const extra: DetailField[] = [];
    edits.forEach((edit, index) => {
      const part = new Builder(edit);
      const before = part.take(OLD_KEYS) ?? "";
      const after = part.take(NEW_KEYS) ?? "";
      if (edits.length > 1) diff.push({ sign: " ", line: `@@ ${index + 1}/${edits.length}` });
      diff.push(...part.lines("-", before), ...part.lines("+", after));
      extra.push(...part.rest().map((item) => ({ ...item, key: `edits[${index + 1}].${item.key}` })));
      if (part.invisible) builder.invisible = true;
    });
    return { kind: "edit", path: path === null ? null : builder.show(path), main: null, diff, fields: builder.rest(extra) };
  }
  const write = WRITE.test(name);
  if (!write && !EDIT.test(name) && !NOTEBOOK.test(name)) return null;
  const path = builder.take(PATH_KEYS);
  const before = write ? null : builder.take(OLD_KEYS);
  const after = write ? builder.take(CONTENT_KEYS) : (builder.take(NEW_KEYS) ?? builder.take(CONTENT_KEYS));
  if (after === null && before === null) return null;
  const diff = [...builder.lines("-", before ?? ""), ...builder.lines("+", after ?? "")];
  return { kind: write ? "write" : "edit", path: path === null ? null : builder.show(path), main: null, diff, fields: builder.rest() };
}

function command(builder: Builder): Omit<ApprovalDetail, "truncated" | "invisible"> | null {
  for (const key of ["command", "cmd"]) {
    const value = builder.record[key];
    if (typeof value !== "string" && !Array.isArray(value)) continue;
    builder.used.add(key);
    const main = builder.show(typeof value === "string" ? value : argv(value));
    return { kind: "command", path: null, main, diff: null, fields: builder.rest() };
  }
  return null;
}

export function approvalDetail(item: { toolName: string; toolInput: unknown }): ApprovalDetail {
  const input = item.toolInput;
  const record = asRecord(input);
  const truncated = hasTruncation(record, input, item);
  if (!record) {
    const raw = input == null ? "" : typeof input === "string" ? input : text(input);
    const builder = new Builder({});
    if (PATCH.test(item.toolName) && raw) {
      const { diff, files } = patchLines(builder, raw);
      return { kind: "patch", path: files.length ? files.join("\n") : null, main: null, diff, fields: [], truncated, invisible: builder.invisible };
    }
    const main = raw ? builder.show(raw) : null;
    return { kind: COMMAND.test(item.toolName) ? "command" : "params", path: null, main, diff: null, fields: [], truncated, invisible: builder.invisible };
  }
  const builder = new Builder(record);
  const shaped = editLike(builder, item.toolName) ?? (COMMAND.test(item.toolName) ? command(builder) : null);
  if (shaped) return { ...shaped, truncated, invisible: builder.invisible };
  const plain = new Builder(record);
  const fields = plain.rest();
  return { kind: "params", path: null, main: null, diff: null, fields, truncated, invisible: plain.invisible };
}

export function detailText(detail: ApprovalDetail): string {
  const out: string[] = [];
  if (detail.path !== null) out.push(detail.path);
  for (const line of detail.diff ?? []) out.push(`${line.sign} ${line.line}`);
  if (detail.main !== null) out.push(detail.main);
  for (const field of detail.fields) out.push(`${field.key}: ${field.value}`);
  return out.join("\n");
}
