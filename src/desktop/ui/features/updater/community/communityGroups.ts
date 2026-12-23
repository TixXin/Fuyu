const RAW_BASE_URL = "https://raw.githubusercontent.com/TixXin/fuyu/main/docs/assets/community/";
const API_BASE_URL = "https://api.github.com/repos/TixXin/fuyu/contents/docs/assets/community/";
const SITE_BASE_URL = "https://fuyu.tix.xin/lists/community/";
export const COMMUNITY_PAGE_URL = "https://github.com/TixXin/fuyu/tree/main/docs/assets/community";
export const COMMUNITY_SWITCH_MS = 3_000;
export const COMMUNITY_TIMEOUT_MS = 6_000;

export type CommunityPlatform = "wechat" | "qq" | "discord" | "telegram" | "other";
export type CommunityLocale = "zh-CN" | "en";

export type CommunityGroup = {
  id: string;
  platform: CommunityPlatform;
  name: Record<CommunityLocale, string>;
  note: Record<CommunityLocale, string> | null;
  qr: string | null;
  expiresAt: string | null;
  number: string | null;
  link: string | null;
  locales: CommunityLocale[] | null;
};

export type CommunitySource = "raw" | "api" | "site";

export type CommunityList = { groups: CommunityGroup[]; source: CommunitySource; images: Record<string, Blob> };

export const COMMUNITY_SOURCES: readonly CommunitySource[] = ["raw", "api", "site"];

const PLATFORMS = new Set<CommunityPlatform>(["wechat", "qq", "discord", "telegram", "other"]);
const LOCALES: CommunityLocale[] = ["zh-CN", "en"];
const IMAGE_NAME = /^[a-z0-9][a-z0-9-]*\.(png|jpe?g|webp)$/;
const DATE = /^\d{4}-\d{2}-\d{2}$/;

export function communityUrl(source: CommunitySource, file: string) {
  if (source === "api") return `${API_BASE_URL}${file}?ref=main`;
  return `${source === "site" ? SITE_BASE_URL : RAW_BASE_URL}${file}`;
}

function text(value: unknown): Record<CommunityLocale, string> | null {
  if (typeof value === "string" && value.trim()) return { "zh-CN": value.trim(), en: value.trim() };
  if (!value || typeof value !== "object") return null;
  const record = value as Record<string, unknown>;
  const zh = typeof record["zh-CN"] === "string" ? record["zh-CN"].trim() : "";
  const en = typeof record.en === "string" ? record.en.trim() : "";
  if (!zh && !en) return null;
  return { "zh-CN": zh || en, en: en || zh };
}

function httpsLink(value: unknown) {
  if (typeof value !== "string") return null;
  try {
    const url = new URL(value);
    return url.protocol === "https:" ? url.href : null;
  } catch {
    return null;
  }
}

function parseGroup(value: unknown): CommunityGroup | null {
  if (!value || typeof value !== "object") return null;
  const item = value as Record<string, unknown>;
  const name = text(item.name);
  if (typeof item.id !== "string" || !item.id || !name) return null;
  const platform = PLATFORMS.has(item.platform as CommunityPlatform) ? (item.platform as CommunityPlatform) : "other";
  const qr = typeof item.qr === "string" && IMAGE_NAME.test(item.qr) ? item.qr : null;
  const number = typeof item.number === "string" && /^[\w-]{1,32}$/.test(item.number) ? item.number : null;
  const link = httpsLink(item.link);
  if (!qr && !number && !link) return null;
  const locales = Array.isArray(item.locales) ? LOCALES.filter((locale) => (item.locales as unknown[]).includes(locale)) : null;
  return {
    id: item.id,
    platform,
    name,
    note: text(item.note),
    qr,
    expiresAt: typeof item.expiresAt === "string" && DATE.test(item.expiresAt) ? item.expiresAt : null,
    number,
    link,
    locales: locales && locales.length > 0 ? locales : null,
  };
}

export function parseCommunityList(raw: unknown): CommunityGroup[] | null {
  if (!raw || typeof raw !== "object") return null;
  const data = raw as Record<string, unknown>;
  if (data.version !== 1 || !Array.isArray(data.groups)) return null;
  return data.groups.map(parseGroup).filter((group): group is CommunityGroup => group !== null);
}

export function groupsFor(groups: CommunityGroup[], locale: CommunityLocale) {
  return groups.filter((group) => !group.locales || group.locales.includes(locale));
}

export function isExpired(group: CommunityGroup, now = new Date()) {
  if (!group.expiresAt) return false;
  const [year, month, day] = group.expiresAt.split("-").map(Number);
  return now.getTime() >= new Date(year, month - 1, day + 1).getTime();
}

export type Fetcher = (url: string, init: RequestInit) => Promise<Pick<Response, "ok" | "json" | "blob">>;

async function read<T>(fetcher: Fetcher, source: CommunitySource, file: string, timeoutMs: number, take: (response: Awaited<ReturnType<Fetcher>>) => Promise<T>) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const headers: Record<string, string> = source === "api" ? { Accept: "application/vnd.github.raw+json" } : {};
    const response = await fetcher(communityUrl(source, file), { signal: controller.signal, cache: "no-cache", headers });
    return response.ok ? await take(response) : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

export async function loadCommunityImage(fetcher: Fetcher, file: string, source: CommunitySource = "api", timeoutMs = COMMUNITY_TIMEOUT_MS): Promise<Blob | null> {
  const extension = file.split(".").pop();
  const type = `image/${extension === "jpg" ? "jpeg" : extension}`;
  return read(fetcher, source, file, timeoutMs, async (response) => new Blob([await response.blob()], { type }));
}

async function loadImages(fetcher: Fetcher, groups: CommunityGroup[]) {
  const files = [...new Set(groups.flatMap((group) => (group.qr && !isExpired(group) ? [group.qr] : [])))];
  const loaded = await Promise.all(files.map(async (file) => [file, await loadCommunityImage(fetcher, file)] as const));
  return Object.fromEntries(loaded.filter((entry): entry is [string, Blob] => entry[1] !== null));
}

export async function loadCommunityList(fetcher: Fetcher, switchMs = COMMUNITY_SWITCH_MS): Promise<CommunityList | null> {
  for (const source of COMMUNITY_SOURCES) {
    const timeoutMs = source === "site" ? COMMUNITY_TIMEOUT_MS : switchMs;
    const groups = await read(fetcher, source, "community.json", timeoutMs, async (response) => parseCommunityList(await response.json()));
    if (groups) return { groups, source, images: source === "api" ? await loadImages(fetcher, groups) : {} };
  }
  return null;
}
