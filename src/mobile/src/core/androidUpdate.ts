export const GITHUB_RELEASES_URL = "https://github.com/TixXin/fuyu/releases";
export const GITHUB_TAGS_API_URL = "https://api.github.com/repos/TixXin/fuyu/git/matching-refs/tags/mobile-v";
export const GITHUB_RELEASE_BY_TAG_API_URL = "https://api.github.com/repos/TixXin/fuyu/releases/tags/";
export const MOBILE_TAG_PREFIX = "mobile-v";
export const DEFAULT_UPDATE_TIMEOUT_MS = 8000;

const PLAY_STORE_INSTALLER = "com.android.vending";
const ALLOWED_HOST = "github.com";
const ALLOWED_PATH_PREFIX = "/tixxin/fuyu/releases";
const MAX_NOTES_LENGTH = 260;
const TAG_REF_PREFIX = "refs/tags/";
const MAX_RELEASE_LOOKUPS = 3;

export interface Semver {
  major: number;
  minor: number;
  patch: number;
  prerelease: readonly (number | string)[];
}

export interface GitHubReleaseItem {
  tag_name?: unknown;
  html_url?: unknown;
  draft?: unknown;
  prerelease?: unknown;
  body?: unknown;
}

export interface MobileReleaseInfo {
  tagName: string;
  version: string;
  semver: Semver;
  htmlUrl: string;
  notes: string;
}

export type AndroidUpdateResult =
  | { kind: "upToDate"; currentVersion: string; latestVersion: string | null }
  | { kind: "updateAvailable"; currentVersion: string; latestVersion: string; tagName: string; releaseUrl: string; notes: string }
  | { kind: "rateLimited"; downloadUrl: string }
  | { kind: "error"; downloadUrl: string };

export interface CheckAndroidUpdateOptions {
  currentVersion: string;
  fetchImpl?: typeof fetch;
  timeoutMs?: number;
}

export function isGooglePlayInstaller(installerPackage: string | null | undefined): boolean {
  return typeof installerPackage === "string" && installerPackage.trim() === PLAY_STORE_INSTALLER;
}

export function shouldShowAndroidUpdateCheck(platform: string, installerPackage?: string | null): boolean {
  if (platform !== "android") return false;
  return !isGooglePlayInstaller(installerPackage);
}

export function readAndroidInstallerPackage(nativeModules: Record<string, unknown> | null | undefined): string | null {
  if (!nativeModules || typeof nativeModules !== "object") return null;
  try {
    const fuyuPush = nativeModules.FuyuPush as Record<string, unknown> | undefined;
    if (fuyuPush && typeof fuyuPush.installerPackage === "function") {
      const value = (fuyuPush.installerPackage as () => unknown)();
      if (typeof value === "string" && value.trim()) return value.trim();
    }
    const expoApp = nativeModules.ExpoApplication as Record<string, unknown> | undefined;
    if (expoApp && typeof expoApp.installerPackageName === "string" && expoApp.installerPackageName.trim()) {
      return expoApp.installerPackageName.trim();
    }
  } catch {
    return null;
  }
  return null;
}

function parsePrerelease(raw: string): (number | string)[] | null {
  const parts = raw.split(".");
  const parsed: (number | string)[] = [];
  for (const part of parts) {
    if (!part || !/^[0-9A-Za-z-]+$/.test(part)) return null;
    if (/^\d+$/.test(part)) {
      if (part.length > 1 && part.startsWith("0")) return null;
      parsed.push(Number.parseInt(part, 10));
    } else {
      parsed.push(part);
    }
  }
  return parsed;
}

export function parseSemver(input: string): Semver | null {
  if (typeof input !== "string") return null;
  const match = input.match(/^v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/);
  if (!match) return null;
  const prerelease = match[4] ? parsePrerelease(match[4]) : [];
  if (prerelease === null) return null;
  return {
    major: Number.parseInt(match[1], 10),
    minor: Number.parseInt(match[2], 10),
    patch: Number.parseInt(match[3], 10),
    prerelease,
  };
}

export function compareSemver(a: Semver, b: Semver): number {
  if (a.major !== b.major) return a.major - b.major;
  if (a.minor !== b.minor) return a.minor - b.minor;
  if (a.patch !== b.patch) return a.patch - b.patch;
  const aPre = a.prerelease;
  const bPre = b.prerelease;
  if (aPre.length === 0 && bPre.length === 0) return 0;
  if (aPre.length === 0) return 1;
  if (bPre.length === 0) return -1;
  const len = Math.min(aPre.length, bPre.length);
  for (let i = 0; i < len; i += 1) {
    const left = aPre[i];
    const right = bPre[i];
    if (left === right) continue;
    const leftNum = typeof left === "number";
    const rightNum = typeof right === "number";
    if (leftNum && rightNum) return left - right;
    if (leftNum) return -1;
    if (rightNum) return 1;
    return String(left).localeCompare(String(right));
  }
  return aPre.length - bPre.length;
}

export function isNewerVersion(currentVersion: string, candidateVersion: string): boolean {
  const current = parseSemver(currentVersion);
  const candidate = parseSemver(candidateVersion);
  if (!current || !candidate) return false;
  return compareSemver(candidate, current) > 0;
}

export function parseMobileReleaseTag(tagName: string): { version: string; semver: Semver } | null {
  if (typeof tagName !== "string" || !tagName.startsWith(MOBILE_TAG_PREFIX)) return null;
  const versionText = tagName.slice(MOBILE_TAG_PREFIX.length);
  if (versionText.startsWith("v") || versionText.includes("+")) return null;
  const semver = parseSemver(versionText);
  if (!semver || semver.prerelease.length > 0) return null;
  return {
    version: `${semver.major}.${semver.minor}.${semver.patch}`,
    semver,
  };
}

export function isAllowedReleaseUrl(rawUrl: string): boolean {
  if (typeof rawUrl !== "string" || rawUrl.length === 0) return false;
  if (!rawUrl.toLowerCase().startsWith(`https://${ALLOWED_HOST}${ALLOWED_PATH_PREFIX}`)) return false;
  if (rawUrl.includes("\\") || /%2e|%2f|%5c/i.test(rawUrl)) return false;
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    return false;
  }
  if (parsed.protocol !== "https:") return false;
  if (parsed.username !== "" || parsed.password !== "" || parsed.port !== "") return false;
  if (parsed.hostname.toLowerCase() !== ALLOWED_HOST) return false;
  const path = parsed.pathname.toLowerCase();
  if (path !== ALLOWED_PATH_PREFIX && !path.startsWith(`${ALLOWED_PATH_PREFIX}/`)) return false;
  const segments = path.split("/");
  if (segments.some((segment) => segment === "." || segment === "..")) return false;
  return true;
}

export function summarizeReleaseNotes(body: unknown): string {
  if (typeof body !== "string") return "";
  const cleaned = body
    .replace(/\r\n/g, "\n")
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"))
    .join("\n");
  if (cleaned.length <= MAX_NOTES_LENGTH) return cleaned;
  return `${cleaned.slice(0, MAX_NOTES_LENGTH - 1).trimEnd()}…`;
}

export function pickLatestMobileRelease(releases: readonly GitHubReleaseItem[]): MobileReleaseInfo | null {
  let best: MobileReleaseInfo | null = null;
  for (const item of releases) {
    if (!item || typeof item !== "object") continue;
    if (item.draft === true || item.prerelease === true) continue;
    if (typeof item.tag_name !== "string" || typeof item.html_url !== "string") continue;
    const parsedTag = parseMobileReleaseTag(item.tag_name);
    if (!parsedTag) continue;
    if (!isAllowedReleaseUrl(item.html_url)) continue;
    if (!best || compareSemver(parsedTag.semver, best.semver) > 0) {
      best = {
        tagName: item.tag_name,
        version: parsedTag.version,
        semver: parsedTag.semver,
        htmlUrl: item.html_url,
        notes: summarizeReleaseNotes(item.body),
      };
    }
  }
  return best;
}

async function isRateLimitedResponse(response: Response): Promise<boolean> {
  if (response.status === 429) return true;
  if (response.status !== 403) return false;
  const remaining = response.headers?.get?.("x-ratelimit-remaining");
  if (remaining === "0") return true;
  try {
    const text = await response.text();
    return /rate limit/i.test(text);
  } catch {
    return false;
  }
}

function listMobileTags(refs: readonly unknown[]) {
  const tags: { tagName: string; version: string; semver: Semver }[] = [];
  for (const item of refs) {
    const ref = (item as { ref?: unknown } | null)?.ref;
    if (typeof ref !== "string" || !ref.startsWith(TAG_REF_PREFIX)) continue;
    const tagName = ref.slice(TAG_REF_PREFIX.length);
    const parsedTag = parseMobileReleaseTag(tagName);
    if (parsedTag) tags.push({ tagName, ...parsedTag });
  }
  return tags.sort((a, b) => compareSemver(b.semver, a.semver));
}

async function failedResult(response: Response): Promise<AndroidUpdateResult> {
  const kind = (await isRateLimitedResponse(response)) ? "rateLimited" : "error";
  return { kind, downloadUrl: GITHUB_RELEASES_URL };
}

export async function checkAndroidUpdate({
  currentVersion,
  fetchImpl = fetch,
  timeoutMs = DEFAULT_UPDATE_TIMEOUT_MS,
}: CheckAndroidUpdateOptions): Promise<AndroidUpdateResult> {
  const controller = typeof AbortController === "function" ? new AbortController() : null;
  const timer = controller ? setTimeout(() => controller.abort(), timeoutMs) : null;
  const get = (url: string) =>
    fetchImpl(url, {
      method: "GET",
      headers: { Accept: "application/vnd.github+json" },
      signal: controller?.signal,
    });
  try {
    const response = await get(GITHUB_TAGS_API_URL);
    if (!response.ok) return await failedResult(response);
    const payload: unknown = await response.json();
    if (!Array.isArray(payload)) {
      return { kind: "error", downloadUrl: GITHUB_RELEASES_URL };
    }
    const tags = listMobileTags(payload);
    const newer = tags.filter((tag) => isNewerVersion(currentVersion, tag.version));
    for (const tag of newer.slice(0, MAX_RELEASE_LOOKUPS)) {
      const found = await get(`${GITHUB_RELEASE_BY_TAG_API_URL}${tag.tagName}`);
      if (found.status === 404) continue;
      if (!found.ok) return await failedResult(found);
      const latest = pickLatestMobileRelease([(await found.json()) as GitHubReleaseItem]);
      if (!latest) continue;
      return {
        kind: "updateAvailable",
        currentVersion,
        latestVersion: latest.version,
        tagName: latest.tagName,
        releaseUrl: latest.htmlUrl,
        notes: latest.notes,
      };
    }
    const latestVersion = tags.find((tag) => !isNewerVersion(currentVersion, tag.version))?.version ?? null;
    return { kind: "upToDate", currentVersion, latestVersion };
  } catch {
    return { kind: "error", downloadUrl: GITHUB_RELEASES_URL };
  } finally {
    if (timer !== null) clearTimeout(timer);
  }
}
