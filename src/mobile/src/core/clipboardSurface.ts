export const CLIPBOARD = { plugin: "builtin:clipboard", surface: "clipboard" } as const;
export const CLIP_LIMIT = 50;

export type ClipImage = { width: number; height: number; bytes: number };
export type ClipEntry = { id: string; text: string; truncated: boolean; copiedAt: number; favorite: boolean; kind: "text" | "image"; image?: ClipImage };
export type ClipHistory = { items: ClipEntry[]; hidden: number; maxImageBytes?: number };
export type ClipFilter = "all" | "text" | "links" | "images";
export type ClipAllowed = { read: boolean; write: boolean; control: boolean };
export type ClipPicture = { id: string; size: "thumb" | "original"; mime: string; width: number; height: number; bytes: number; data: string };

const LINK = /^(https?|wss?|ftp):\/\/\S+$|^www\.\S+\.\S+$/i;

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const count = (value: unknown) => (typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : 0);

export function readEntry(value: unknown): ClipEntry | null {
  if (!isObject(value) || typeof value.id !== "string" || !value.id) return null;
  const image = value.kind === "image" && isObject(value.image) ? { width: count(value.image.width), height: count(value.image.height), bytes: count(value.image.bytes) } : null;
  if (!image && typeof value.text !== "string") return null;
  const base = { id: value.id, truncated: value.truncated === true, copiedAt: count(value.copiedAt), favorite: value.favorite === true };
  return image ? { ...base, text: "", truncated: false, kind: "image", image } : { ...base, text: value.text as string, kind: "text" };
}

export function readHistory(value: unknown): ClipHistory {
  const items = isObject(value) && Array.isArray(value.items) ? value.items : [];
  const entries = items.map(readEntry).filter((entry): entry is ClipEntry => entry !== null);
  const maxImageBytes = isObject(value) && typeof value.maxImageBytes === "number" && Number.isInteger(value.maxImageBytes) && value.maxImageBytes > 0 ? value.maxImageBytes : undefined;
  return { items: entries, hidden: isObject(value) ? count(value.hidden) : 0, ...(maxImageBytes !== undefined ? { maxImageBytes } : {}) };
}

export function readClipboardMethods(listed: unknown): string[] | null {
  const surfaces = isObject(listed) && Array.isArray(listed.surfaces) ? listed.surfaces : [];
  const mine = surfaces.find((item) => isObject(item) && item.plugin === CLIPBOARD.plugin && item.surface === CLIPBOARD.surface);
  if (!isObject(mine) || !Array.isArray(mine.methods)) return null;
  return mine.methods.flatMap((entry) => (isObject(entry) && typeof entry.name === "string" ? [entry.name] : []));
}

export function readAllowed(listed: unknown): ClipAllowed | null {
  const surfaces = isObject(listed) && Array.isArray(listed.surfaces) ? listed.surfaces : [];
  const mine = surfaces.find((item) => isObject(item) && item.plugin === CLIPBOARD.plugin && item.surface === CLIPBOARD.surface);
  if (!isObject(mine)) return null;
  const allowed = isObject(mine.allowed) ? mine.allowed : {};
  return { read: allowed.read === true, write: allowed.write === true, control: allowed.control === true };
}

export function pushedEntry(event: unknown): ClipEntry | null {
  if (!isObject(event) || event.plugin !== CLIPBOARD.plugin || event.surface !== CLIPBOARD.surface || event.event !== "captured") return null;
  return isObject(event.data) ? readEntry(event.data.item) : null;
}

export function isListChange(event: unknown): boolean {
  return isObject(event) && event.list === true;
}

export function isCaptured(event: unknown): boolean {
  return isObject(event) && event.plugin === CLIPBOARD.plugin && event.surface === CLIPBOARD.surface && event.event === "captured";
}

export function isChanged(event: unknown): boolean {
  return isObject(event) && event.plugin === CLIPBOARD.plugin && event.surface === CLIPBOARD.surface && event.event === "changed";
}

export function isLink(text: string): boolean {
  return LINK.test(text.trim());
}

export function kindOf(entry: ClipEntry): Exclude<ClipFilter, "all"> {
  if (entry.kind === "image") return "images";
  return isLink(entry.text) ? "links" : "text";
}

export function shownEntries(items: ClipEntry[], filter: ClipFilter, query: string): ClipEntry[] {
  const needle = query.trim().toLowerCase();
  return items.filter((entry) => {
    if (filter !== "all" && kindOf(entry) !== filter) return false;
    return !needle || (entry.kind === "text" && entry.text.toLowerCase().includes(needle));
  });
}

export function withEntry(items: ClipEntry[], entry: ClipEntry): ClipEntry[] {
  return [entry, ...items.filter((item) => item.id !== entry.id)].sort((a, b) => b.copiedAt - a.copiedAt).slice(0, CLIP_LIMIT);
}

export function sendable(text: string): boolean {
  return text.trim().length > 0 && text.length <= 32_768;
}

export function readPicture(value: unknown): ClipPicture | null {
  if (!isObject(value) || typeof value.id !== "string" || typeof value.data !== "string" || !value.data) return null;
  return {
    id: value.id,
    size: value.size === "original" ? "original" : "thumb",
    mime: typeof value.mime === "string" ? value.mime : "image/png",
    width: count(value.width),
    height: count(value.height),
    bytes: count(value.bytes),
    data: value.data,
  };
}

export function clipErrorKey(code: string): "clipNotGranted" | "clipTooLarge" | "clipGone" | "clipBusy" | "clipFailed" {
  if (code === "NOT_GRANTED") return "clipNotGranted";
  if (code === "BUSY") return "clipBusy";
  if (code === "TOO_LARGE") return "clipTooLarge";
  if (code === "NOT_FOUND" || code === "UNKNOWN_SURFACE") return "clipGone";
  return "clipFailed";
}

export function imageLabel(image: ClipImage | undefined): string {
  return image && image.width && image.height ? `${image.width}×${image.height}` : "";
}
