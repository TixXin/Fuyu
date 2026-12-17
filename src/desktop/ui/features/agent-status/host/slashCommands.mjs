import { closeSync, lstatSync, openSync, readdirSync, readSync, realpathSync } from "node:fs";
import { homedir } from "node:os";
import { isAbsolute, join, sep } from "node:path";

const HEAD_BYTES = 512;
const MAX_DEPTH = 2;
const MAX_FILES_PER_ROOT = 100;
const MAX_CUSTOM_COMMANDS = 60;
const MAX_DESC_CHARS = 120;
const SAFE_COMMAND_NAME = /^[a-zA-Z0-9][a-zA-Z0-9._:-]{0,63}$/;
const UNSAFE_CHARS = new RegExp("[\\x00-\\x1f\\x7f-\\x9f\\u200b-\\u200f\\u202a-\\u202e\\u2066-\\u2069\\ufeff]", "g");

export const CLAUDE_BUILTIN_SLASH_COMMANDS = Object.freeze([
  Object.freeze({
    name: "/compact",
    description: "Compress conversation history to free context",
    descriptions: Object.freeze({ "zh-CN": "压缩对话历史，腾出上下文空间", en: "Compress conversation history to free context" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/clear",
    description: "Clear conversation history and start fresh",
    descriptions: Object.freeze({ "zh-CN": "清空当前对话记录，重新开始", en: "Clear conversation history and start fresh" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/review",
    description: "Review recent code changes",
    descriptions: Object.freeze({ "zh-CN": "审查最近的代码改动", en: "Review recent code changes" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/plan",
    description: "Switch to plan mode before making changes",
    descriptions: Object.freeze({ "zh-CN": "进入计划模式，先出方案再动手", en: "Switch to plan mode before making changes" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/cost",
    description: "Show token usage and cost for this session",
    descriptions: Object.freeze({ "zh-CN": "查看本次会话的用量和费用", en: "Show token usage and cost for this session" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/context",
    description: "Show current context window usage",
    descriptions: Object.freeze({ "zh-CN": "查看当前上下文窗口占用情况", en: "Show current context window usage" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/status",
    description: "Show session, model, and account status",
    descriptions: Object.freeze({ "zh-CN": "查看当前会话、模型和状态", en: "Show session, model, and account status" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/diff",
    description: "Inspect uncommitted changes",
    descriptions: Object.freeze({ "zh-CN": "查看当前未提交的代码改动", en: "Inspect uncommitted changes" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/model",
    description: "Switch or inspect the active model",
    descriptions: Object.freeze({ "zh-CN": "切换或查看当前使用的模型", en: "Switch or inspect the active model" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/init",
    description: "Initialize or update the project guide",
    descriptions: Object.freeze({ "zh-CN": "初始化或更新项目说明文件", en: "Initialize or update the project guide" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/memory",
    description: "View or edit memory files",
    descriptions: Object.freeze({ "zh-CN": "查看或整理记忆文件", en: "View or edit memory files" }),
    source: "builtin",
  }),
  Object.freeze({
    name: "/help",
    description: "Show available commands and help",
    descriptions: Object.freeze({ "zh-CN": "查看可用命令和使用说明", en: "Show available commands and help" }),
    source: "builtin",
  }),
]);

export function isClaudeProvider(provider) {
  return provider === "claudeCode" || provider === "claude";
}

function cleanText(raw) {
  if (typeof raw !== "string") return "";
  const cleaned = raw.replace(UNSAFE_CHARS, " ").replace(/\s+/g, " ").trim();
  if (!cleaned) return "";
  if (cleaned.length <= MAX_DESC_CHARS) return cleaned;
  return `${cleaned.slice(0, MAX_DESC_CHARS - 1).trimEnd()}…`;
}

function unquoteYaml(raw) {
  const trimmed = raw.trim();
  if (trimmed.length >= 2) {
    const first = trimmed[0];
    const last = trimmed[trimmed.length - 1];
    if ((first === "\"" && last === "\"") || (first === "'" && last === "'")) {
      return trimmed.slice(1, -1);
    }
  }
  return trimmed;
}

export function extractFirstLineDescription(headText) {
  if (typeof headText !== "string" || !headText) return "";
  const normalized = headText.replace(/^\ufeff/, "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  const lines = normalized.split("\n");
  let index = 0;
  while (index < lines.length && lines[index].trim() === "") index += 1;
  if (index >= lines.length || lines[index].trim() !== "---") return "";
  let foundDescription = "";
  let closedAt = -1;
  for (let i = index + 1; i < lines.length; i += 1) {
    const rawLine = lines[i];
    const trimmed = rawLine.trim();
    if (trimmed === "---" || trimmed === "...") {
      closedAt = i;
      break;
    }
    if (foundDescription) continue;
    const match = /^description\s*:\s*(.*)$/i.exec(rawLine);
    if (match) {
      const value = unquoteYaml(match[1]);
      if (value && value !== "|" && value !== ">" && value !== "|-" && value !== ">-") {
        foundDescription = value;
      }
    }
  }
  if (closedAt < 0 || !foundDescription) return "";
  return cleanText(foundDescription);
}

function readHead(filePath) {
  let fd = null;
  try {
    fd = openSync(filePath, "r");
    const buffer = Buffer.alloc(HEAD_BYTES);
    const read = readSync(fd, buffer, 0, HEAD_BYTES, 0);
    return read > 0 ? buffer.toString("utf8", 0, read) : "";
  } catch {
    return "";
  } finally {
    if (fd !== null) {
      try {
        closeSync(fd);
      } catch {
        undefined;
      }
    }
  }
}

function isInsideRoot(rootReal, targetReal) {
  if (targetReal === rootReal) return true;
  const prefix = rootReal.endsWith(sep) ? rootReal : `${rootReal}${sep}`;
  return targetReal.startsWith(prefix);
}

function resolveVerifiedCommandsRoot(baseDir, segments) {
  if (!baseDir || !isAbsolute(baseDir)) return null;
  let current = baseDir;
  let baseReal;
  try {
    const baseStat = lstatSync(current);
    if (baseStat.isSymbolicLink() || !baseStat.isDirectory()) return null;
    baseReal = realpathSync(current);
  } catch {
    return null;
  }
  let currentReal = baseReal;
  for (const segment of segments) {
    current = join(current, segment);
    try {
      const stat = lstatSync(current);
      if (stat.isSymbolicLink() || !stat.isDirectory()) return null;
      currentReal = realpathSync(current);
      if (!isInsideRoot(baseReal, currentReal)) return null;
    } catch {
      return null;
    }
  }
  return { rootDir: current, rootReal: currentReal };
}

function scanCommandsDir(baseDir, segments, source, remainingBudget) {
  if (remainingBudget <= 0) return [];
  const verified = resolveVerifiedCommandsRoot(baseDir, segments);
  if (!verified) return [];
  const { rootDir, rootReal } = verified;

  const found = [];
  let scanned = 0;

  const walk = (dir, prefix, depth) => {
    if (depth > MAX_DEPTH || scanned >= MAX_FILES_PER_ROOT || found.length >= remainingBudget) return;
    let entries;
    try {
      entries = readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    entries.sort((a, b) => a.name.localeCompare(b.name));
    for (const entry of entries) {
      if (scanned >= MAX_FILES_PER_ROOT || found.length >= remainingBudget) break;
      if (!entry.name || entry.name.startsWith(".") || entry.name === "node_modules") continue;
      if (entry.isSymbolicLink()) continue;
      const fullPath = join(dir, entry.name);
      let stat;
      let real;
      try {
        stat = lstatSync(fullPath);
        if (stat.isSymbolicLink()) continue;
        real = realpathSync(fullPath);
        if (!isInsideRoot(rootReal, real)) continue;
      } catch {
        continue;
      }
      if (stat.isDirectory()) {
        if (depth < MAX_DEPTH) {
          walk(fullPath, prefix ? `${prefix}:${entry.name}` : entry.name, depth + 1);
        }
        continue;
      }
      if (!stat.isFile()) continue;
      scanned += 1;
      if (!/\.md$/i.test(entry.name)) continue;
      const stem = entry.name.slice(0, -3);
      const rawName = prefix ? `${prefix}:${stem}` : stem;
      if (!SAFE_COMMAND_NAME.test(rawName)) continue;
      const description = extractFirstLineDescription(readHead(fullPath));
      found.push({ name: `/${rawName}`, description, source });
    }
  };

  walk(rootDir, "", 0);
  return found;
}

export function readClaudeSlashCommands(options = {}) {
  const cwd = typeof options.cwd === "string" && options.cwd.trim() ? options.cwd.trim() : null;
  const home = typeof options.homeDir === "string" && options.homeDir.trim() ? options.homeDir.trim() : homedir();
  const configDir = options.claudeConfigDir !== undefined
    ? (typeof options.claudeConfigDir === "string" ? options.claudeConfigDir.trim() : "")
    : (typeof process.env.CLAUDE_CONFIG_DIR === "string" ? process.env.CLAUDE_CONFIG_DIR.trim() : "");

  const projectCommands = cwd && isAbsolute(cwd)
    ? scanCommandsDir(cwd, [".claude", "commands"], "project", MAX_CUSTOM_COMMANDS)
    : [];
  const userBudget = Math.max(0, MAX_CUSTOM_COMMANDS - projectCommands.length);
  const userCommands = configDir && isAbsolute(configDir)
    ? scanCommandsDir(configDir, ["commands"], "user", userBudget)
    : (home && isAbsolute(home) ? scanCommandsDir(home, [".claude", "commands"], "user", userBudget) : []);

  const seen = new Set();
  const merged = [];
  for (const item of [...projectCommands, ...userCommands]) {
    const key = item.name.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    merged.push(item);
  }
  for (const builtin of CLAUDE_BUILTIN_SLASH_COMMANDS) {
    const key = builtin.name.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    merged.push({
      name: builtin.name,
      description: builtin.description,
      descriptions: { ...builtin.descriptions },
      source: builtin.source,
    });
  }
  return merged;
}
