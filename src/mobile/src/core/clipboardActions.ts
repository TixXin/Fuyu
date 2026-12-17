import type { ClipAllowed, ClipEntry } from "./clipboardSurface.ts";

export type ClipMutationErrorKey =
  | "clipNotGranted"
  | "clipGone"
  | "clipDeleteFavorite"
  | "clipFeatureUnsupported"
  | "surfaceBusy"
  | "filesOffline"
  | "clipFailed";

const PREVIEW_MAX = 60;

export function canFavoriteClipboard(allowed: ClipAllowed | null, online: boolean, methods: readonly string[] | null): boolean {
  return Boolean(online && allowed?.write && Array.isArray(methods) && methods.includes("setFavorite"));
}

export function canRemoveClipboard(allowed: ClipAllowed | null, online: boolean, methods: readonly string[] | null): boolean {
  return Boolean(online && allowed?.write && Array.isArray(methods) && methods.includes("remove"));
}

export function applyFavorite(items: readonly ClipEntry[], id: string, favorite: boolean): ClipEntry[] {
  return items.map((item) => (item.id === id ? { ...item, favorite } : item));
}

export function applyRemove(items: readonly ClipEntry[], id: string): ClipEntry[] {
  return items.filter((item) => item.id !== id);
}

export function isFavoriteDeleteBlocked(entry: Pick<ClipEntry, "favorite">): boolean {
  return entry.favorite === true;
}

export function deleteConfirmPreview(entry: ClipEntry, imageLabelText: string): string {
  const raw = entry.kind === "image" ? imageLabelText.trim() : entry.text.replace(/\s+/g, " ").trim();
  const chars = [...raw];
  if (chars.length <= PREVIEW_MAX) return raw;
  return `${chars.slice(0, PREVIEW_MAX - 1).join("")}…`;
}

export function clipMutationErrorKey(code: string): ClipMutationErrorKey {
  if (code === "NOT_GRANTED") return "clipNotGranted";
  if (code === "NOT_FOUND" || code === "UNKNOWN_SURFACE") return "clipGone";
  if (code === "FAVORITE_PROTECTED" || code === "favorite") return "clipDeleteFavorite";
  if (code === "UNSUPPORTED" || code === "NOT_DECLARED" || code === "METHOD_NOT_FOUND" || code === "UNKNOWN_METHOD") return "clipFeatureUnsupported";
  if (code === "RATE_LIMITED" || code === "BUSY") return "surfaceBusy";
  if (code === "NO_LINK" || code === "TIMEOUT" || code === "CLOSED") return "filesOffline";
  return "clipFailed";
}
