import type { Block, Message } from "./MessageView.tsx";

const INJECTED_TAGS = [
  "system-reminder",
  "side-sessions-event",
  "ci-monitor-event",
  "task-notification",
  "cross-session-message",
  "local-command-caveat",
  "local-command-stdout",
  "local-command-stderr",
  "environment_context",
  "turn_aborted",
  "user-prompt-submit-hook",
] as const;

const BASH_OUTPUT_TAGS = ["bash-stdout", "bash-stderr"] as const;

const MARKER_SYMBOLS = new Set(["↩", "⋯", "✓"]);

function stripTagSpans(text: string, tag: string): string {
  const open = `<${tag}`;
  const close = `</${tag}>`;
  let out = "";
  let rest = text;
  while (true) {
    const start = rest.indexOf(open);
    if (start < 0) break;
    const after = rest.slice(start + open.length);
    const first = after[0];
    if (first !== ">" && first !== " " && first !== "\t" && first !== "\r" && first !== "\n") {
      out += rest.slice(0, start + open.length);
      rest = after;
      continue;
    }
    out += rest.slice(0, start);
    const openEnd = after.indexOf(">");
    if (openEnd < 0) return out;
    const body = after.slice(openEnd + 1);
    const closeStart = body.indexOf(close);
    rest = closeStart < 0 ? "" : body.slice(closeStart + close.length);
  }
  return out + rest;
}

function stripTags(text: string, tags: readonly string[]): string {
  let result = text;
  for (const tag of tags) result = stripTagSpans(result, tag);
  return result;
}

function tagContent(text: string, tag: string): string | null {
  const open = `<${tag}>`;
  const start = text.indexOf(open);
  if (start < 0) return null;
  const bodyStart = start + open.length;
  const end = text.indexOf(`</${tag}>`, bodyStart);
  if (end < 0) return null;
  return text.slice(bodyStart, end);
}

function collapseBlankLines(text: string): string {
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  const out: string[] = [];
  let blanks = 0;
  for (const line of lines) {
    if (!line.trim()) {
      blanks += 1;
      if (blanks <= 1 && out.length > 0) out.push("");
    } else {
      blanks = 0;
      out.push(line);
    }
  }
  return out.join("\n").trim();
}

export function stripReplyMarker(text: string): string {
  const trimmed = text.trimEnd();
  const lastBreak = trimmed.lastIndexOf("\n");
  const rest = lastBreak < 0 ? "" : trimmed.slice(0, lastBreak);
  const last = (lastBreak < 0 ? trimmed : trimmed.slice(lastBreak + 1)).trim().replace(/[\uFE0E\uFE0F]+$/g, "");
  return MARKER_SYMBOLS.has(last) ? rest.trimEnd() : text;
}

export function cleanUserMessageText(raw: string): string {
  let cleaned = stripTags(raw, INJECTED_TAGS).trim();
  if (cleaned === "Another Claude session sent a message:") return "";
  if (cleaned.startsWith("Another Claude session sent a message:")) {
    cleaned = cleaned.slice("Another Claude session sent a message:".length).trimStart();
  }
  if (!cleaned) return "";
  if (cleaned.startsWith("Caveat:") && cleaned.includes("local commands")) return "";
  if (cleaned.startsWith("This session is being continued from a previous conversation that ran out of context.")) return "";
  if (cleaned.includes("<command-name>")) {
    const name = tagContent(cleaned, "command-name")?.trim() ?? "";
    if (!name) return "";
    const args = tagContent(cleaned, "command-args")?.trim() ?? "";
    return args ? `${name} ${args}` : name;
  }
  if (cleaned.includes("<bash-input>")) {
    const withoutOut = stripTags(cleaned, BASH_OUTPUT_TAGS);
    const cmd = tagContent(withoutOut, "bash-input")?.trim();
    if (cmd) return cmd;
  }
  return collapseBlankLines(cleaned);
}

export function cleanAssistantMessageText(raw: string): string {
  const stripped = stripTags(raw, ["system-reminder"]);
  return collapseBlankLines(stripReplyMarker(stripped.trim()));
}

function cleanBlock(role: string, block: Block): Block | null {
  if (block.kind !== "text") return block;
  const text = role === "user" ? cleanUserMessageText(block.text) : cleanAssistantMessageText(block.text);
  if (!text) return null;
  return text === block.text ? block : { ...block, text };
}

export function cleanTranscriptMessages(messages: Message[]): Message[] {
  const out: Message[] = [];
  for (const message of messages) {
    let changed = false;
    const blocks: Block[] = [];
    for (const block of message.blocks) {
      const cleaned = cleanBlock(message.role, block);
      if (cleaned !== block) changed = true;
      if (cleaned) blocks.push(cleaned);
    }
    if (!blocks.length) continue;
    out.push(changed ? { ...message, blocks } : message);
  }
  return out;
}
