import { readJson, writeJson } from "../../../lib/storage.ts";

export const SOURCE_OFFSETS_STORAGE_KEY = "fuyu-lyrics-source-offsets";
export const MAX_SOURCE_OFFSETS = 64;
export const BROWSER_LEAD_COMPENSATION_MS = -380;
export const NATIVE_LEAD_COMPENSATION_MS = -280;
const LIMIT_MS = 10_000;

export type LyricsSourceKind = "browser" | "native";
export type LyricsSourceOffsets = Record<string, number>;

const KNOWN_BROWSER_TOKENS = new Set([
  "chrome",
  "chromium",
  "msedge",
  "edge",
  "edgemac",
  "firefox",
  "safari",
  "brave",
  "opera",
  "vivaldi",
  "arc",
  "zen",
  "floorp",
  "waterfox",
  "librewolf",
  "thorium",
  "yandex",
  "qqbrowser",
  "360chrome",
  "360chromex",
  "360se",
  "sogouexplorer",
  "quark",
  "browser",
]);

const KNOWN_BROWSER_PHRASES = [
  "google chrome",
  "microsoft edge",
  "brave browser",
  "mozilla firefox",
  "zen browser",
  "microsoft.microsoftedge",
  "com.google.chrome",
  "com.microsoft.edgemac",
  "com.apple.safari",
  "org.mozilla.firefox",
  "company.thebrowser.browser",
  "com.brave.browser",
  "com.operasoftware.opera",
  "com.vivaldi.vivaldi",
  "app.zen-browser",
];

const EXCLUDED_PROCESSES = new Set(["doubao", "doubao.exe"]);

function isExcludedBrowser(raw: string): boolean {
  const normalized = raw.replace(/\//g, "\\").toLowerCase();
  if (normalized.includes("\\application\\app\\")) return true;
  const leaf = normalized.split(/[\\!]/).pop()?.trim() ?? "";
  return EXCLUDED_PROCESSES.has(leaf) || EXCLUDED_PROCESSES.has(leaf.replace(/\.exe$/, ""));
}

export function classifyLyricsSource(sourceApp: string | null | undefined): LyricsSourceKind | null {
  if (typeof sourceApp !== "string") return null;
  const trimmed = sourceApp.trim();
  if (!trimmed) return null;
  if (isExcludedBrowser(trimmed)) return "native";
  const lowered = trimmed.toLowerCase();
  if (KNOWN_BROWSER_PHRASES.some((phrase) => lowered.includes(phrase))) return "browser";
  const segment = lowered.split(/[\\/!]/).pop()?.trim() ?? lowered;
  const stem = segment.replace(/\.exe$/, "");
  if (KNOWN_BROWSER_TOKENS.has(stem)) return "browser";
  const parts = lowered.split(/[^a-z0-9]+/).filter(Boolean);
  if (parts.some((part) => KNOWN_BROWSER_TOKENS.has(part))) return "browser";
  return "native";
}

export function lyricsSourceKey(source: { sourceApp?: string | null; activeSessionId?: string | null }): string | null {
  const raw = (typeof source.sourceApp === "string" && source.sourceApp.trim()) || (typeof source.activeSessionId === "string" && source.activeSessionId.trim()) || "";
  if (!raw) return null;
  return raw.toLowerCase();
}

export function defaultLyricsLeadMs(sourceApp: string | null | undefined, enabled: boolean, estimated = false): number {
  if (!enabled || estimated) return 0;
  const kind = classifyLyricsSource(sourceApp);
  if (kind === "browser") return BROWSER_LEAD_COMPENSATION_MS;
  if (kind === "native") return NATIVE_LEAD_COMPENSATION_MS;
  return 0;
}

export function clampSourceOffset(ms: number): number {
  return Math.max(-LIMIT_MS, Math.min(LIMIT_MS, Math.round(ms / 100) * 100));
}

export function setSourceOffset(offsets: LyricsSourceOffsets, key: string, ms: number): LyricsSourceOffsets {
  const normalizedKey = key.trim().toLowerCase();
  if (!normalizedKey) return offsets;
  const entries = Object.entries(offsets).filter(([other]) => other !== normalizedKey);
  const value = clampSourceOffset(ms);
  if (value !== 0) entries.push([normalizedKey, value]);
  return Object.fromEntries(entries.slice(-MAX_SOURCE_OFFSETS));
}

export function normalizeSourceOffsets(value: unknown): LyricsSourceOffsets {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const map = new Map<string, number>();
  for (const [rawKey, rawMs] of Object.entries(value as Record<string, unknown>)) {
    const key = rawKey.trim().toLowerCase();
    if (!key || typeof rawMs !== "number" || !Number.isFinite(rawMs)) continue;
    const ms = clampSourceOffset(rawMs);
    if (ms === 0) continue;
    map.delete(key);
    map.set(key, ms);
  }
  return Object.fromEntries([...map.entries()].slice(-MAX_SOURCE_OFFSETS));
}

export function loadSourceOffsets(): LyricsSourceOffsets {
  return normalizeSourceOffsets(readJson(SOURCE_OFFSETS_STORAGE_KEY));
}

export function saveSourceOffsets(offsets: LyricsSourceOffsets) {
  writeJson(SOURCE_OFFSETS_STORAGE_KEY, offsets);
}

export function effectiveLyricsOffsetMs({
  globalOffsetMs,
  adaptiveLead,
  sourceApp,
  estimated = false,
  sourceOffsetMs = 0,
  songOffsetMs = 0,
}: {
  globalOffsetMs: number;
  adaptiveLead: boolean;
  sourceApp: string | null | undefined;
  estimated?: boolean;
  sourceOffsetMs?: number;
  songOffsetMs?: number;
}): number {
  return globalOffsetMs + defaultLyricsLeadMs(sourceApp, adaptiveLead, estimated) + sourceOffsetMs + songOffsetMs;
}
