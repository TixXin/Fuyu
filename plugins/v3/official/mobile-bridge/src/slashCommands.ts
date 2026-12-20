import type { AgentSlashCommand, AgentSlashCommandsResult } from "@fuyu/plugin-services";

const UNSUPPORTED_CODES = new Set([
  "no-method",
  "unsupported",
  "not-ready",
  "unknown-method",
  "UNKNOWN_METHOD",
  "METHOD_NOT_FOUND",
  "UNSUPPORTED",
  "NOT_DECLARED",
]);
const SAFE_COMMAND = /^\/[a-zA-Z0-9][a-zA-Z0-9._:-]{0,63}$/;
const SOURCES = new Set(["builtin", "project", "user"]);
const MAX_COMMANDS = 100;
const MAX_DESC = 120;

type Ref = { provider: string; sessionId: string };

type SlashCommandsControl = {
  slashCommands?: (params: Ref) => Promise<unknown>;
};

function cleanDescription(value: unknown): string {
  if (typeof value !== "string") return "";
  const trimmed = value.replace(/\s+/g, " ").trim();
  return trimmed.length <= MAX_DESC ? trimmed : `${trimmed.slice(0, MAX_DESC - 1).trimEnd()}…`;
}

export function sanitizeSlashCommandsResult(ref: Ref, raw: unknown): AgentSlashCommandsResult {
  const list = Array.isArray((raw as { commands?: unknown } | null)?.commands)
    ? ((raw as { commands: unknown[] }).commands)
    : [];
  const seen = new Set<string>();
  const commands: AgentSlashCommand[] = [];
  for (const item of list) {
    if (commands.length >= MAX_COMMANDS) break;
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const record = item as Record<string, unknown>;
    const name = typeof record.name === "string" ? record.name.trim() : "";
    if (!SAFE_COMMAND.test(name)) continue;
    const key = name.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const description = cleanDescription(record.description);
    const source = typeof record.source === "string" && SOURCES.has(record.source)
      ? (record.source as AgentSlashCommand["source"])
      : "builtin";
    const rawDescriptions = record.descriptions;
    let descriptions: { "zh-CN": string; en: string } | undefined;
    if (rawDescriptions && typeof rawDescriptions === "object" && !Array.isArray(rawDescriptions)) {
      const zhText = cleanDescription((rawDescriptions as Record<string, unknown>)["zh-CN"]);
      const enText = cleanDescription((rawDescriptions as Record<string, unknown>).en);
      if (zhText || enText) {
        descriptions = { "zh-CN": zhText || description, en: enText || description };
      }
    }
    commands.push({
      name,
      description,
      ...(descriptions ? { descriptions } : {}),
      source,
    });
  }
  return { provider: ref.provider, sessionId: ref.sessionId, commands };
}

export async function listSlashCommandsForPhone(
  control: SlashCommandsControl | null | undefined,
  ref: Ref,
): Promise<AgentSlashCommandsResult> {
  const empty: AgentSlashCommandsResult = { provider: ref.provider, sessionId: ref.sessionId, commands: [] };
  if (!control || typeof control.slashCommands !== "function") return empty;
  try {
    return sanitizeSlashCommandsResult(ref, await control.slashCommands(ref));
  } catch (error) {
    const code = String((error as { code?: unknown } | null)?.code ?? "");
    if (UNSUPPORTED_CODES.has(code)) return empty;
    throw error;
  }
}
