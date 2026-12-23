import type { UpdateBackup } from "../../lib/settings-backup/api";
import { BACKUP_KEYS } from "../../lib/settings-backup/backup.ts";
import { fileKeys, fingerprint, settingsFileText } from "../../lib/settings-backup/settingsFile.ts";
import { SETTINGS_FILE_SYNCED_KEY } from "../../lib/settings-backup/storage.ts";
import { compareVersions, parseVersion, type ReleaseEntry } from "./releaseHistory.ts";
import { CHANNEL_KEY, normalizeUpdatePreferences, UPDATE_PREFERENCES_KEY } from "./storage.ts";

export const MIN_ROLLBACK_VERSION = "0.3.11";
export const MAX_ROLLBACK_RECENT = 5;
export const MAX_ROLLBACK_STABLE = 2;

const MIN_PARSED = parseVersion(MIN_ROLLBACK_VERSION);
const CHANNEL_LEFT_SETTINGS_FILE = parseVersion("0.4.0-beta.2");

export function canRollbackTo(target: string, current: string): boolean {
  if (!MIN_PARSED) return false;
  const parsedTarget = parseVersion(target);
  const parsedCurrent = parseVersion(current);
  if (!parsedTarget || !parsedCurrent) return false;
  return compareVersions(parsedTarget, parsedCurrent) < 0 && compareVersions(parsedTarget, MIN_PARSED) >= 0;
}

export function recentRollbackVersions(
  releases: readonly ReleaseEntry[],
  current: string,
  recentLimit = MAX_ROLLBACK_RECENT,
  stableLimit = MAX_ROLLBACK_STABLE,
): string[] {
  const candidates = releases
    .map((entry) => ({ version: entry.version, parsed: parseVersion(entry.version) }))
    .filter((item): item is { version: string; parsed: NonNullable<ReturnType<typeof parseVersion>> } => (
      item.parsed !== null && canRollbackTo(item.version, current)
    ))
    .sort((left, right) => compareVersions(right.parsed, left.parsed));

  const seen = new Set<string>();
  const picked: { version: string; parsed: NonNullable<ReturnType<typeof parseVersion>> }[] = [];
  let stableCount = 0;

  for (const item of candidates) {
    if (seen.has(item.version)) continue;
    const isStable = item.parsed.beta === null;
    const takeRecent = picked.length < recentLimit;
    const takeStable = isStable && stableCount < stableLimit;
    if (!takeRecent && !takeStable) continue;
    seen.add(item.version);
    picked.push(item);
    if (isStable) stableCount += 1;
  }

  return picked
    .sort((left, right) => compareVersions(right.parsed, left.parsed))
    .map((item) => item.version);
}

export function findMatchingBackup(backups: readonly UpdateBackup[], targetVersion: string): UpdateBackup | null {
  const target = parseVersion(targetVersion);
  if (!target) return null;
  return backups.find((backup) => {
    if (backup.toVersion === "sync") return false;
    const from = parseVersion(backup.fromVersion);
    return from !== null && compareVersions(from, target) === 0;
  }) ?? null;
}

export function findPreviousVersionBackup(backups: readonly UpdateBackup[], currentVersion: string): UpdateBackup | null {
  const current = parseVersion(currentVersion);
  if (!current) return null;
  const eligible = backups.filter((backup) => (
    backup.toVersion !== "sync" && canRollbackTo(backup.fromVersion, currentVersion)
  ));
  if (eligible.length === 0) return null;
  const direct = eligible.find((backup) => {
    const to = parseVersion(backup.toVersion);
    return to !== null && compareVersions(to, current) === 0;
  });
  return direct ?? eligible[0];
}

function listsChannelInSettingsFile(version: string) {
  const parsed = parseVersion(version);
  return parsed !== null && CHANNEL_LEFT_SETTINGS_FILE !== null && compareVersions(parsed, CHANNEL_LEFT_SETTINGS_FILE) < 0;
}

function fingerprintIn(version: string, snapshot: Record<string, string>): string | null {
  const inFile = fileKeys(settingsFileText(snapshot, new Date(0)));
  if (!inFile) return null;
  const channel = snapshot[CHANNEL_KEY];
  if (channel === undefined || !listsChannelInSettingsFile(version)) return fingerprint(inFile);
  const at = BACKUP_KEYS.indexOf(UPDATE_PREFERENCES_KEY);
  return fingerprint({ ...inFile, [CHANNEL_KEY]: channel }, [...BACKUP_KEYS.slice(0, at), CHANNEL_KEY, ...BACKUP_KEYS.slice(at)]);
}

export function mergeRollbackPreferences(
  snapshot: Record<string, string>,
  options: { targetVersion: string; skipVersion: string; switchToStable: boolean; lastCheckedAt?: number | null },
): Record<string, string> {
  let parsed: unknown = null;
  const raw = snapshot[UPDATE_PREFERENCES_KEY];
  if (typeof raw === "string") {
    try {
      parsed = JSON.parse(raw);
    } catch {
      parsed = null;
    }
  }
  const nextPrefs = {
    ...normalizeUpdatePreferences(parsed),
    skippedVersion: options.skipVersion,
    ...(options.lastCheckedAt == null ? {} : { lastCheckedAt: options.lastCheckedAt }),
  };
  const merged: Record<string, string> = {
    ...snapshot,
    [UPDATE_PREFERENCES_KEY]: JSON.stringify(nextPrefs),
  };
  if (snapshot[SETTINGS_FILE_SYNCED_KEY] === undefined) {
    const synced = fingerprintIn(options.targetVersion, snapshot);
    if (synced !== null) merged[SETTINGS_FILE_SYNCED_KEY] = synced;
  }
  if (options.switchToStable) {
    merged[CHANNEL_KEY] = "stable";
  }
  return merged;
}
