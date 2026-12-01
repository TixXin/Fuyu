import type { SessionProvider } from "../agents.ts";

export type AgentAskChoice = { id: string; label: string };

export type AgentAsk = {
  id: number;
  source: string;
  name: string;
  cwd: string | null;
  title: string;
  body: string | null;
  options: AgentAskChoice[];
  allowText: boolean;
  askedAt: number;
  expiresAt: number;
};

export type AgentAskCaller = { source: string; name: string; cwd: string | null; allowedAt: number };

export type AgentAskReply = { option: string | null; text: string | null };

const PROVIDERS: [string, SessionProvider][] = [
  ["claude", "claudeCode"],
  ["codex", "codex"],
  ["cursor", "cursor"],
  ["opencode", "opencode"],
  ["qwen", "qwen"],
  ["kimi", "kimiCode"],
  ["copilot", "copilot"],
  ["droid", "droid"],
];

function text(value: unknown): string | null {
  return typeof value === "string" && value.trim() ? value : null;
}

function choice(value: unknown): AgentAskChoice | null {
  const item = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const id = text(item.id);
  const label = text(item.label);
  return id && label ? { id, label } : null;
}

export function normalizeAsks(payload: unknown): AgentAsk[] {
  const list = payload && typeof payload === "object" ? (payload as Record<string, unknown>).asks : null;
  if (!Array.isArray(list)) return [];
  return list.flatMap((value): AgentAsk[] => {
    const item = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
    const id = typeof item.id === "number" && Number.isInteger(item.id) && item.id > 0 ? item.id : null;
    const source = text(item.source);
    const title = text(item.title);
    if (id === null || !source || !title) return [];
    const options = Array.isArray(item.options) ? item.options.map(choice).filter((option): option is AgentAskChoice => option !== null) : [];
    return [{
      id,
      source,
      name: text(item.name) ?? source,
      cwd: text(item.cwd),
      title,
      body: text(item.body),
      options: options.length >= 2 ? options : [],
      allowText: item.allowText === true,
      askedAt: typeof item.askedAt === "number" ? item.askedAt : 0,
      expiresAt: typeof item.expiresAt === "number" ? item.expiresAt : 0,
    }];
  }).sort((a, b) => a.id - b.id);
}

export function askProvider(source: string): SessionProvider | null {
  const client = source.replace(/^mcp-?/, "");
  return PROVIDERS.find(([prefix]) => client.startsWith(prefix))?.[1] ?? null;
}

export function callerKey(caller: { source: string; cwd: string | null }): string {
  return `${caller.source}\n${caller.cwd ?? ""}`;
}

export function normalizeCallers(value: unknown): AgentAskCaller[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  return value.flatMap((entry): AgentAskCaller[] => {
    const item = entry && typeof entry === "object" ? (entry as Record<string, unknown>) : {};
    const source = text(item.source);
    if (!source) return [];
    const caller = { source, name: text(item.name) ?? source, cwd: text(item.cwd), allowedAt: typeof item.allowedAt === "number" ? item.allowedAt : 0 };
    const key = callerKey(caller);
    if (seen.has(key)) return [];
    seen.add(key);
    return [caller];
  });
}

export function isAllowedCaller(callers: readonly AgentAskCaller[], ask: { source: string; cwd: string | null }): boolean {
  const key = callerKey(ask);
  return callers.some((caller) => callerKey(caller) === key);
}

export function withCaller(callers: readonly AgentAskCaller[], ask: AgentAsk, now: number): AgentAskCaller[] {
  if (isAllowedCaller(callers, ask)) return [...callers];
  return [...callers, { source: ask.source, name: ask.name, cwd: ask.cwd, allowedAt: now }];
}

export function withoutCaller(callers: readonly AgentAskCaller[], key: string): AgentAskCaller[] {
  return callers.filter((caller) => callerKey(caller) !== key);
}

export function replyOf(answers: Record<string, string> | undefined): AgentAskReply {
  const option = answers?.option?.trim() || null;
  const reply = answers?.text?.trim() || null;
  return { option, text: reply };
}
