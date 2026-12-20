import type { TextKey } from "../../i18n/zh.ts";
import { planCallProgress } from "./planCall.ts";

type Kind = { verb: TextKey; keys: string[]; base?: boolean };

const KINDS: [RegExp, Kind][] = [
  [/^(bash|shell|exec_command|run_shell_command|local_shell|run_terminal_cmd|execute_command|terminal)$/i, { verb: "toolRan", keys: ["command", "cmd"] }],
  [/^(read|read_file|view|view_file|open_file|readfile|cat)$/i, { verb: "toolRead", keys: ["file_path", "path", "filePath", "target_file", "file"], base: true }],
  [/^(edit|multiedit|str_replace|str_replace_editor|replace|edit_file|apply_patch|patch|search_replace|notebookedit)$/i, { verb: "toolEdited", keys: ["file_path", "path", "filePath", "target_file", "notebook_path", "file"], base: true }],
  [/^(write|write_file|create_file|writefile)$/i, { verb: "toolWrote", keys: ["file_path", "path", "filePath", "target_file", "file"], base: true }],
  [/^(grep|glob|search|grep_search|find|file_search|codebase_search|search_files|rg)$/i, { verb: "toolSearched", keys: ["pattern", "query", "regex", "glob"] }],
  [/^(ls|list|list_dir|list_directory|list_files)$/i, { verb: "toolListed", keys: ["path", "dir", "directory"], base: true }],
  [/^(webfetch|web_fetch|fetch|read_url|open_url)$/i, { verb: "toolFetched", keys: ["url"] }],
  [/^(websearch|web_search|google_search|search_web)$/i, { verb: "toolWebSearched", keys: ["query", "q"] }],
  [/^(task|agent|spawn_agent|subagent)$/i, { verb: "toolAgent", keys: ["description", "prompt"] }],
  [/^(todowrite|update_plan|todo_write|write_todos|update_steps|mcp__ccd_turn__update_plan|taskcreate|taskupdate)$/i, { verb: "toolTodos", keys: [] }],
];

const ANY_KEYS = ["command", "file_path", "path", "url", "pattern", "query", "description", "prompt"];

function parse(input: string): Record<string, unknown> | null {
  try {
    const value: unknown = JSON.parse(input);
    return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

function pick(input: string | undefined, keys: string[]): string | null {
  if (!input) return null;
  const record = parse(input);
  for (const key of keys) {
    const value = record ? record[key] : new RegExp(`"${key}"\\s*:\\s*"((?:[^"\\\\]|\\\\.)*)`).exec(input)?.[1];
    if (typeof value === "string" && value.trim()) return value.replace(/\\n/g, "\n").replace(/\\"/g, '"').trim();
    if (Array.isArray(value) && typeof value[0] === "string") return value.join(" ");
  }
  return null;
}

function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

const RUNNING_VERBS: Partial<Record<TextKey, TextKey>> = {
  toolRan: "workingToolRun",
  toolRead: "workingToolRead",
  toolEdited: "workingToolEdit",
  toolWrote: "workingToolWrite",
  toolSearched: "workingToolSearch",
  toolFetched: "workingToolFetch",
  toolWebSearched: "workingToolWebSearch",
  toolAgent: "workingToolAgent",
  toolTodos: "workingToolTodos",
  toolListed: "workingToolList",
};

export function runningToolVerb(verb: TextKey | null): TextKey | null {
  return verb ? (RUNNING_VERBS[verb] ?? null) : null;
}

export function toolVerbKey(verb: TextKey | null, running: boolean): TextKey | null {
  return running ? runningToolVerb(verb) : verb;
}

export type ToolLabel = { verb: TextKey | null; name: string; target: string | null };

export function toolLabel(name: string, input: string | undefined, result?: { output: string }): ToolLabel {
  const kind = KINDS.find(([pattern]) => pattern.test(name))?.[1];
  if (kind?.verb === "toolTodos") return { verb: kind.verb, name, target: planCallProgress(name, input, result?.output) };
  if (!kind) return { verb: null, name, target: pick(input, ANY_KEYS)?.split("\n")[0] ?? null };
  const raw = pick(input, kind.keys);
  const target = raw ? (kind.base ? baseName(raw) : raw.split("\n")[0]) : null;
  return { verb: kind.verb, name, target };
}

export function prettyInput(input: string | undefined): string {
  if (!input) return "";
  const record = parse(input);
  return record ? JSON.stringify(record, null, 2) : input;
}

export type EditDiff = { removed: string[]; added: string[] };

export function editDiff(input: string | undefined): EditDiff | null {
  const record = input ? parse(input) : null;
  if (!record) return null;
  const before = record.old_string ?? record.oldString ?? record.old_str;
  const after = record.new_string ?? record.newString ?? record.new_str ?? record.content;
  if (typeof after !== "string") return null;
  return { removed: typeof before === "string" && before ? before.split("\n") : [], added: after ? after.split("\n") : [] };
}
