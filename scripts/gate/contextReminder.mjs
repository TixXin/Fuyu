#!/usr/bin/env node
import { closeSync, fstatSync, mkdirSync, openSync, readFileSync, readSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const FIRST_REMINDER = 350_000;
const STEP = 100_000;
const TAIL_BYTES = 512 * 1024;

export function lastContextTokens(text) {
  const lines = text.split("\n");
  for (let i = lines.length - 1; i >= 0; i -= 1) {
    if (!lines[i].includes('"usage"')) continue;
    let entry;
    try {
      entry = JSON.parse(lines[i]);
    } catch {
      continue;
    }
    const usage = entry.type === "assistant" && !entry.isSidechain ? entry.message?.usage : null;
    if (!usage) continue;
    const total = (usage.input_tokens ?? 0) + (usage.cache_read_input_tokens ?? 0) + (usage.cache_creation_input_tokens ?? 0);
    if (total > 0) return total;
  }
  return 0;
}

export function readTail(file, bytes = TAIL_BYTES) {
  const fd = openSync(file, "r");
  try {
    const { size } = fstatSync(fd);
    const length = Math.min(size, bytes);
    const buffer = Buffer.alloc(length);
    readSync(fd, buffer, 0, length, size - length);
    return buffer.toString("utf8");
  } finally {
    closeSync(fd);
  }
}

export const reminderLevel = (tokens) => (tokens < FIRST_REMINDER ? 0 : 1 + Math.floor((tokens - FIRST_REMINDER) / STEP));

export function reminderText(tokens) {
  return `本会话上下文已到约 ${Math.round(tokens / 10_000)} 万 token，过了 35 万的换人线。总管、推手、问答这类置顶会话：现在就按 docs/architecture/workflow/sidebar-sessions-plan.md「置顶会话定期换新」写一页交接、开新会话、归档本会话，不再派新活。其他会话：先提交手上的改动，用 pnpm tasks note 记下做到哪，再继续。`;
}

export function contextReminder(input, { stateDir = path.join(tmpdir(), "fuyu-context-reminder"), read = readTail } = {}) {
  if (input?.hook_event_name !== "PostToolUse" || input.agent_id || !input.transcript_path || !/^[\w-]+$/.test(input.session_id ?? "")) return null;
  let tokens;
  try {
    tokens = lastContextTokens(read(input.transcript_path));
  } catch {
    return null;
  }
  const level = reminderLevel(tokens);
  const file = path.join(stateDir, input.session_id);
  let told = 0;
  try {
    told = Number(readFileSync(file, "utf8")) || 0;
  } catch {
    told = 0;
  }
  if (level === told) return null;
  mkdirSync(stateDir, { recursive: true });
  writeFileSync(file, String(level));
  return level > told ? reminderText(tokens) : null;
}

export function main() {
  if (process.env.FUYU_GATE === "off") return;
  let input;
  try {
    input = JSON.parse(readFileSync(0, "utf8"));
  } catch {
    return;
  }
  const context = contextReminder(input);
  if (context) process.stdout.write(`${JSON.stringify({ hookSpecificOutput: { hookEventName: "PostToolUse", additionalContext: context } })}\n`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
