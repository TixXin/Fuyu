import { readJson, writeJson } from "../../../lib/storage.ts";
import { isExpired, loadCommunityImage, parseCommunityList, type CommunityGroup, type CommunityList, type Fetcher } from "./communityGroups.ts";

export const COMMUNITY_COPY_KEY = "fuyu-community-copy";
export const MAX_COPY_IMAGE_CHARS = 300 * 1024;

const DATA_IMAGE = /^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/;

type CopiedImage = { data: string; expiresAt: string | null; savedAt: number };
type Stored = { version: 1; savedAt: number; list: unknown; images: Record<string, CopiedImage> };

export type CommunityCopy = { savedAt: number; groups: CommunityGroup[] };

function isTime(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value) && value > 0;
}

function readImages(value: unknown): Record<string, CopiedImage> {
  if (!value || typeof value !== "object") return {};
  return Object.fromEntries(Object.entries(value as Record<string, Partial<CopiedImage> | null>).filter((entry): entry is [string, CopiedImage] => {
    const image = entry[1];
    return typeof image?.data === "string" && image.data.length <= MAX_COPY_IMAGE_CHARS && DATA_IMAGE.test(image.data)
      && (image.expiresAt === null || typeof image.expiresAt === "string") && isTime(image.savedAt);
  }));
}

function read(): (Stored & { groups: CommunityGroup[] }) | null {
  const raw = readJson(COMMUNITY_COPY_KEY) as Partial<Stored> | null | undefined;
  if (!raw || typeof raw !== "object" || raw.version !== 1 || !isTime(raw.savedAt)) return null;
  const groups = parseCommunityList(raw.list);
  return groups ? { version: 1, savedAt: raw.savedAt, list: raw.list, images: readImages(raw.images), groups } : null;
}

export function readCommunityCopy(): CommunityCopy | null {
  const copy = read();
  return copy && { savedAt: copy.savedAt, groups: copy.groups };
}

export function keepCommunityList(list: unknown, now = Date.now()) {
  const groups = parseCommunityList(list);
  if (!groups) return;
  const images = Object.entries(read()?.images ?? {}).filter(([file, image]) => groups.some((group) => group.qr === file && group.expiresAt === image.expiresAt));
  writeJson(COMMUNITY_COPY_KEY, { version: 1, savedAt: now, list, images: Object.fromEntries(images) } satisfies Stored);
}

export function keepCommunityImage(group: CommunityGroup, data: string, now = Date.now()) {
  const copy = read();
  if (!copy || !group.qr || data.length > MAX_COPY_IMAGE_CHARS || !DATA_IMAGE.test(data)) return;
  if (!copy.groups.some((known) => known.qr === group.qr && known.expiresAt === group.expiresAt)) return;
  const { version, savedAt, list, images } = copy;
  writeJson(COMMUNITY_COPY_KEY, { version, savedAt, list, images: { ...images, [group.qr]: { data, expiresAt: group.expiresAt, savedAt: now } } } satisfies Stored);
}

export function copiedCommunityImage(group: CommunityGroup): { data: string; savedAt: number } | null {
  const image = group.qr ? read()?.images[group.qr] : undefined;
  return image && image.expiresAt === group.expiresAt ? { data: image.data, savedAt: image.savedAt } : null;
}

async function imageData(image: Blob) {
  const bytes = new Uint8Array(await image.arrayBuffer());
  if (bytes.length * 4 > MAX_COPY_IMAGE_CHARS * 3) return null;
  const starts = (...head: number[]) => head.every((byte, index) => bytes[index] === byte);
  if (!starts(0x89, 0x50, 0x4e, 0x47) && !starts(0xff, 0xd8, 0xff) && !starts(0x52, 0x49, 0x46, 0x46)) return null;
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return `data:${image.type};base64,${btoa(binary)}`;
}

export async function keepCommunityBlob(group: CommunityGroup, image: Blob) {
  const data = await imageData(image);
  if (data) keepCommunityImage(group, data);
}

export async function keepCommunityCopy(fetcher: Fetcher, { groups, source, images }: CommunityList) {
  keepCommunityList({ version: 1, groups });
  await Promise.all(groups.map(async (group) => {
    if (!group.qr || isExpired(group)) return;
    const image = images[group.qr] ?? (source === "api" ? null : await loadCommunityImage(fetcher, group.qr, source));
    if (image) await keepCommunityBlob(group, image);
  }));
}
