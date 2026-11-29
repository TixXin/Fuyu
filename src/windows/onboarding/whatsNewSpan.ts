import { compareVersions, parseVersion, type ParsedVersion } from "../../features/updater/releaseHistory.ts";
import type { ReleaseNoteLine } from "../../features/updater/releaseNotes";
import { classifyReleaseTheme, splitHighlightItem } from "./releaseShowcase.ts";

export const SPAN_RELEASE_LIMIT = 6;

export type GuideSpan<T> = { releases: T[]; floor: string | null };

export type SpanTouches = { forms: boolean; wings: boolean };

const baseKey = (parsed: ParsedVersion) => `${parsed.major}.${parsed.minor}.${parsed.patch}`;

export function resolveGuideSpan<T extends { version: string }>(
  entries: readonly T[],
  fromVersion: string | null,
  appVersion: string | null,
  limit = SPAN_RELEASE_LIMIT,
): GuideSpan<T> {
  const sorted = entries
    .map((entry) => ({ entry, parsed: parseVersion(entry.version) }))
    .filter((item): item is { entry: T; parsed: ParsedVersion } => item.parsed !== null)
    .sort((a, b) => compareVersions(b.parsed, a.parsed));
  if (sorted.length === 0) return { releases: [], floor: null };
  const target = appVersion ? parseVersion(appVersion) : null;
  const upto = target ? sorted.filter(({ parsed }) => compareVersions(parsed, target) <= 0) : sorted;
  const candidates = upto.length > 0 ? upto : sorted;
  const newest = candidates[0];
  const from = fromVersion ? parseVersion(fromVersion) : null;
  if (!fromVersion || !from || compareVersions(from, newest.parsed) >= 0) {
    return { releases: [newest.entry], floor: candidates[1]?.entry.version ?? null };
  }
  const span = candidates.filter(({ parsed }) => compareVersions(parsed, from) > 0);
  const stableBases = new Set(span.filter(({ parsed }) => parsed.beta === null).map(({ parsed }) => baseKey(parsed)));
  const releases = span
    .filter(({ parsed }) => parsed.beta === null || !stableBases.has(baseKey(parsed)))
    .slice(0, limit)
    .map(({ entry }) => entry);
  return { releases, floor: fromVersion.trim().replace(/^v/i, "") };
}

export function settingsInSpan<T extends { since: string }>(entries: readonly T[], floor: string | null, ceiling: string): T[] {
  const top = parseVersion(ceiling);
  if (!top) return [];
  const bottom = floor ? parseVersion(floor) : null;
  return entries.filter((entry) => {
    const since = parseVersion(entry.since);
    if (!since || compareVersions(since, top) > 0) return false;
    return bottom ? compareVersions(since, bottom) > 0 : compareVersions(since, top) === 0;
  });
}

export function spanTouches(lines: readonly ReleaseNoteLine[]): SpanTouches {
  const touches: SpanTouches = { forms: false, wings: false };
  for (const line of lines) {
    if (line.kind === "heading") continue;
    const item = splitHighlightItem(line.text);
    const theme = classifyReleaseTheme(item.title || item.raw);
    if (theme === "wing") touches.wings = true;
    if (theme === "appearance" && /形态|form/i.test(item.raw)) touches.forms = true;
  }
  return touches;
}
