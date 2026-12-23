import { createHash } from "node:crypto";
import type { Locale } from "./locale.ts";
import { toolInputFor, type ToolCall } from "./policy.ts";

const MAX_FIELD_CHARS = 256;
const MAX_INPUT_BYTES = 15 * 1024;
const FIRST_TRY_CHARS = 9_000;

const printable = (value: string) => value.replace(/\p{Surrogate}/gu, "\uFFFD");
const field = (value: string) => [...printable(value).replace(/\p{Cc}/gu, "").trim()];
const jsonBytes = (value: unknown) => Buffer.from(JSON.stringify(value)).length;

function sessionField(value: string): string {
  const chars = field(value);
  return chars.length > 0 && chars.length <= MAX_FIELD_CHARS ? chars.join("") : createHash("sha256").update(value).digest("hex");
}

function cwdField(value: string | null): string | null {
  const chars = value === null ? [] : field(value);
  if (chars.length === 0) return null;
  return chars.length <= MAX_FIELD_CHARS ? chars.join("") : `…${chars.slice(1 - MAX_FIELD_CHARS).join("")}`;
}

const NOTE: Record<Locale, (total: number, hidden: number) => string> = {
  "zh-CN": (total, hidden) => `# 命令共 ${total} 个字符，这里只显示开头和结尾，中间略去 ${hidden} 个`,
  en: (total, hidden) => `# This command has ${total} characters. Only its start and end are shown, ${hidden} are left out`,
};

function shownCommand(command: string, locale: Locale, fits: (text: string) => boolean): string {
  if (command.length <= MAX_INPUT_BYTES) {
    const whole = printable(command);
    if (fits(whole)) return whole;
  }
  for (let keep = Math.min(FIRST_TRY_CHARS, command.length - 1); ; keep = Math.floor(keep * 0.6)) {
    const tail = Math.floor(keep / 3);
    const head = keep - tail;
    const parts = [NOTE[locale](command.length, command.length - keep), command.slice(0, head), "…", command.slice(command.length - tail)];
    const text = printable(parts.join("\n"));
    if (fits(text)) return text;
  }
}

export function submissionFor(call: ToolCall, locale: Locale) {
  const cwd = cwdField(call.cwd);
  const inputOf = (command: string) => toolInputFor({ ...call, command, cwd });
  const command = shownCommand(call.command, locale, (text) => jsonBytes(inputOf(text)) <= MAX_INPUT_BYTES);
  return { agent: "antigravity" as const, sessionId: sessionField(call.sessionId), toolName: call.toolName, toolInput: inputOf(command), ...(cwd ? { cwd } : {}) };
}
