import type { Lang } from "../i18n/format.ts";
import type { TextSelection } from "../ui/session/voiceText.ts";

export type SlashCommandSource = "builtin" | "project" | "user";

export type SlashCommandItem = {
  name: string;
  description: string;
  descriptions?: { "zh-CN"?: string; en?: string };
  source?: SlashCommandSource;
};

export type SlashQueryMatch = {
  query: string;
  start: number;
  end: number;
};

const SAFE_COMMAND = /^\/[a-zA-Z0-9][a-zA-Z0-9._:-]{0,63}$/;
const TRIGGER_PATTERN = /^\/([a-zA-Z0-9._:-]*)$/;
const UNSAFE_CHARS = new RegExp("[\\x00-\\x1f\\x7f-\\x9f\\u200b-\\u200f\\u202a-\\u202e\\u2066-\\u2069\\ufeff]", "g");
const MAX_COMMANDS = 100;
const MAX_DESC = 120;

function cleanDesc(raw: unknown): string {
  if (typeof raw !== "string") return "";
  const cleaned = raw.replace(UNSAFE_CHARS, " ").replace(/\s+/g, " ").trim();
  if (!cleaned) return "";
  return cleaned.length <= MAX_DESC ? cleaned : `${cleaned.slice(0, MAX_DESC - 1).trimEnd()}…`;
}

export function supportsSlashCommands(about: { methods?: string[] } | null | undefined): boolean {
  return Boolean(about && Array.isArray(about.methods) && about.methods.includes("control.slashCommands"));
}

export function normalizeSlashCommands(raw: unknown): SlashCommandItem[] {
  const list = Array.isArray(raw)
    ? raw
    : Array.isArray((raw as { commands?: unknown } | null)?.commands)
      ? ((raw as { commands: unknown[] }).commands)
      : [];
  const seen = new Set<string>();
  const out: SlashCommandItem[] = [];
  for (const item of list) {
    if (out.length >= MAX_COMMANDS) break;
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const record = item as Record<string, unknown>;
    const name = typeof record.name === "string" ? record.name.trim() : "";
    if (!SAFE_COMMAND.test(name)) continue;
    const key = name.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const description = cleanDesc(record.description);
    const source = record.source === "project" || record.source === "user" || record.source === "builtin"
      ? record.source
      : undefined;
    let descriptions: { "zh-CN"?: string; en?: string } | undefined;
    if (record.descriptions && typeof record.descriptions === "object" && !Array.isArray(record.descriptions)) {
      const zhText = cleanDesc((record.descriptions as Record<string, unknown>)["zh-CN"]);
      const enText = cleanDesc((record.descriptions as Record<string, unknown>).en);
      if (zhText || enText) {
        descriptions = { ...(zhText ? { "zh-CN": zhText } : {}), ...(enText ? { en: enText } : {}) };
      }
    }
    out.push({
      name,
      description,
      ...(descriptions ? { descriptions } : {}),
      ...(source ? { source } : {}),
    });
  }
  return out;
}

export function slashCommandDescription(item: SlashCommandItem, lang: Lang): string {
  const localized = lang === "zh" ? item.descriptions?.["zh-CN"] : item.descriptions?.en;
  return (localized && localized.trim()) || item.description;
}

export function detectSlashQuery(text: string, selection: TextSelection | null): SlashQueryMatch | null {
  if (!text || text[0] !== "/") return null;
  const cursor = selection && selection.start >= 0 && selection.end >= selection.start && selection.end <= text.length
    ? (selection.start === selection.end ? selection.end : null)
    : text.length;
  if (cursor === null || cursor < 1) return null;
  const before = text.slice(0, cursor);
  const match = TRIGGER_PATTERN.exec(before);
  if (!match) return null;
  let tokenEnd = cursor;
  while (tokenEnd < text.length && !/\s/.test(text[tokenEnd])) {
    if (!/[a-zA-Z0-9._:-]/.test(text[tokenEnd])) return null;
    tokenEnd += 1;
  }
  return { query: match[1], start: 0, end: tokenEnd };
}

export function filterSlashCommands(
  commands: readonly SlashCommandItem[],
  query: string,
  lang: Lang,
): SlashCommandItem[] {
  if (!commands.length) return [];
  const needle = query.trim().toLowerCase();
  if (!needle) return [...commands];
  const prefixMatches: SlashCommandItem[] = [];
  const nameMatches: SlashCommandItem[] = [];
  const descMatches: SlashCommandItem[] = [];
  for (const item of commands) {
    const bare = item.name.slice(1).toLowerCase();
    if (bare.startsWith(needle)) {
      prefixMatches.push(item);
      continue;
    }
    if (bare.includes(needle)) {
      nameMatches.push(item);
      continue;
    }
    const desc = slashCommandDescription(item, lang).toLowerCase();
    if (desc.includes(needle)) {
      descMatches.push(item);
    }
  }
  return [...prefixMatches, ...nameMatches, ...descMatches];
}

export function applySlashCommand(
  text: string,
  match: SlashQueryMatch,
  commandName: string,
): { text: string; cursor: number } {
  const before = text.slice(0, match.start);
  const after = text.slice(match.end);
  const addSpace = after.length === 0 || !/^\s/.test(after);
  const inserted = `${commandName}${addSpace ? " " : ""}`;
  const cursor = before.length + inserted.length;
  return { text: `${before}${inserted}${after}`, cursor };
}

export function slashMenuMaxHeight(windowHeight: number): number {
  if (!Number.isFinite(windowHeight) || windowHeight <= 0) return 180;
  return Math.min(220, Math.max(120, Math.round(windowHeight * 0.24)));
}
