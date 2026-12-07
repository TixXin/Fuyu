import { basename, resolve } from "node:path";
import { locate, normalizeMsysPath, operands, shellCommands } from "./shell.mjs";

const READERS = new Set(["cat", "head", "tail", "sed", "less", "more", "bat", "nl", "awk", "get-content", "gc", "type"]);
const SHELL_TOOLS = ["Bash", "PowerShell", "run_command"];
const RECORD = /"type":\s?"(assistant|attachment|PLANNER_RESPONSE)"/;
const sameFile = process.platform === "win32" ? (a, b) => a.toLowerCase() === b.toLowerCase() : (a, b) => a === b;

function unwrapArg(value) {
  if (typeof value !== "string") return "";
  const trimmed = value.trim();
  if (trimmed.length >= 2 && trimmed.startsWith('"') && trimmed.endsWith('"')) {
    try {
      const parsed = JSON.parse(trimmed);
      if (typeof parsed === "string") return parsed;
    } catch {
      return trimmed;
    }
  }
  return value;
}

function escapeRegex(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function skillLoaded(text, skill) {
  if ([`"skill":"${skill}"`, `"skill": "${skill}"`, `<command-name>/${skill}</command-name>`].some((mark) => text.includes(mark))) {
    return true;
  }
  const skillPath = new RegExp(`skills[/\\\\]+${escapeRegex(skill)}[/\\\\]+SKILL\\.md$`, "i");
  for (const entry of entries(text, [skill, "SKILL.md"])) {
    for (const call of toolCalls(entry)) {
      if ((call.name === "Read" || call.name === "read_file") && skillPath.test(readArgPath(call))) return true;
    }
  }
  return false;
}

export function readTargets(command, { base, powershell = false, home } = {}) {
  const found = [];
  for (const entry of shellCommands(command, { powershell })) {
    const name = (entry.words[0] ?? "").replaceAll("\\", "/").split("/").pop().toLowerCase();
    if (!READERS.has(name)) continue;
    if (name === "sed" && entry.words.some((word) => /^-[a-zA-Z]*i/.test(word) || word.startsWith("--in-place"))) continue;
    for (const word of operands(entry)) found.push(locate(base, entry, word, home));
  }
  return found;
}

function entries(text, needles) {
  const found = [];
  for (const line of text.split("\n")) {
    if (!needles.every((needle) => line.includes(needle))) continue;
    if (!RECORD.test(line)) continue;
    try {
      found.push(JSON.parse(line));
    } catch {
      continue;
    }
  }
  return found;
}

function toolCalls(entry) {
  if (entry.type === "assistant") {
    const content = entry.message?.content;
    return Array.isArray(content) ? content.filter((block) => block?.type === "tool_use") : [];
  }
  if (entry.type === "PLANNER_RESPONSE") {
    return Array.isArray(entry.tool_calls) ? entry.tool_calls : [];
  }
  return [];
}

function readArgPath(call) {
  if (call.name === "Read") return String(call.input?.file_path ?? "");
  if (call.name === "read_file") return unwrapArg(call.args?.Path ?? call.args?.path ?? "");
  return "";
}

function shellArgCommand(call) {
  if (call.name === "run_command") return unwrapArg(call.args?.CommandLine ?? call.args?.command ?? "");
  return String(call.input?.command ?? "");
}

export function hasRead(text, file, { root, home } = {}) {
  const wanted = resolve(normalizeMsysPath(root), normalizeMsysPath(file));
  const matches = (path, base) => typeof path === "string" && path !== "" && sameFile(resolve(normalizeMsysPath(base), normalizeMsysPath(path)), wanted);
  for (const entry of entries(text, [basename(file)])) {
    const base = typeof entry.cwd === "string" ? normalizeMsysPath(entry.cwd) : normalizeMsysPath(root);
    if (entry.type === "attachment" && entry.attachment?.type === "instructions") {
      if ((entry.attachment.files ?? []).some((loaded) => matches(loaded?.path, base))) return true;
    }
    for (const call of toolCalls(entry)) {
      if ((call.name === "Read" || call.name === "read_file") && matches(readArgPath(call), base)) return true;
      if (SHELL_TOOLS.includes(call.name)) {
        const targets = readTargets(shellArgCommand(call), { base, powershell: call.name === "PowerShell", home });
        if (targets.some((target) => sameFile(target, wanted))) return true;
      }
    }
  }
  return false;
}
