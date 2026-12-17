import { ParamError, sessionRef } from "./model.ts";

export const ATTACHMENT_DIRECT_BYTES = 20 * 1024 * 1024;
export const ATTACHMENT_RELAY_BYTES = 5 * 1024 * 1024;
export const ATTACHMENT_SESSION_BYTES = 50 * 1024 * 1024;
export const ATTACHMENT_TOTAL_BYTES = 200 * 1024 * 1024;
export const ATTACHMENT_MAX_SESSION_FILES = 50;
export const ATTACHMENT_MAX_TOTAL_FILES = 200;
export const ATTACHMENT_MAX_PER_PROMPT = 5;
export const ATTACHMENT_TTL_MS = 24 * 60 * 60 * 1000;
export const ATTACHMENT_ACTIVE_GRACE_MS = 5 * 60 * 1000;
export const ATTACHMENT_SWEEP_MS = 15 * 60 * 1000;

const UNSAFE_CHARS = /[\u0000-\u001f\u007f<>:"/\\|?*]/g;
const RESERVED_WIN = /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i;
const SAFE_SESSION_ID = /^[A-Za-z0-9._:@-]+$/;
const SAFE_PROVIDER = /^[A-Za-z0-9._-]+$/;
const ENCODER = new TextEncoder();

export const FALLBACK_EXTENSION = ".bin";

export const ALLOWED_EXTENSIONS = new Set<string>([
  ".png",
  ".jpg",
  ".jpeg",
  ".webp",
  ".gif",
  ".heic",
  ".heif",
  ".bmp",
  ".pdf",
  ".txt",
  ".md",
  ".markdown",
  ".log",
  ".csv",
  ".tsv",
  ".json",
  ".jsonl",
  ".yaml",
  ".yml",
  ".toml",
  ".ini",
  ".diff",
  ".patch",
]);

const MIME_EXT: Record<string, string> = {
  "image/jpeg": ".jpg",
  "image/jpg": ".jpg",
  "image/png": ".png",
  "image/webp": ".webp",
  "image/gif": ".gif",
  "image/heic": ".heic",
  "image/heif": ".heif",
  "image/bmp": ".bmp",
  "application/pdf": ".pdf",
  "text/plain": ".txt",
  "text/markdown": ".md",
  "text/csv": ".csv",
  "application/json": ".json",
};

export type AttachmentKind = "image" | "file";
export type AttachmentCaller = { deviceId: string; session?: { link?: { kind?: string | null } } };

export function attachmentError(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

export function attachmentLink(caller: AttachmentCaller): string | null {
  return caller.session?.link?.kind ?? null;
}

export function attachmentLimit(link: string | null): number {
  return link === "lan" || link === "tailscale" ? ATTACHMENT_DIRECT_BYTES : ATTACHMENT_RELAY_BYTES;
}

export function safeDisplayName(raw: string): string {
  const leaf = raw.split(/[\\/]/).pop() ?? "";
  let clean = leaf.replace(UNSAFE_CHARS, "_").replace(/\.\.+/g, "_").trim().replace(/^[.\s]+|[.\s]+$/g, "");
  if (!clean) clean = "attachment";
  if (RESERVED_WIN.test(clean)) clean = `_${clean}`;
  if (clean.length <= 120) return clean;
  const dot = clean.lastIndexOf(".");
  const ext = dot > 0 && clean.length - dot <= 12 ? clean.slice(dot) : "";
  return clean.slice(0, 120 - ext.length) + ext;
}

export function safeExtension(raw: string, mime?: string): string {
  const leaf = (raw.split(/[\\/]/).pop() ?? "").replace(/[\u0000-\u001f\u007f]/g, "");
  const dot = leaf.lastIndexOf(".");
  if (dot > 0) {
    const ext = leaf.slice(dot).toLowerCase();
    return ALLOWED_EXTENSIONS.has(ext) ? ext : FALLBACK_EXTENSION;
  }
  const cleanMime = typeof mime === "string" ? mime.trim().toLowerCase() : "";
  const fromMime = MIME_EXT[cleanMime];
  return fromMime && ALLOWED_EXTENSIONS.has(fromMime) ? fromMime : FALLBACK_EXTENSION;
}

const DOT_DOT = /\.\./;

export function validateAttachmentSessionRef(params: Record<string, unknown>): { provider: string; sessionId: string } {
  const ref = sessionRef(params);
  if (!SAFE_PROVIDER.test(ref.provider) || DOT_DOT.test(ref.provider)) {
    throw new ParamError("provider contains invalid characters");
  }
  if (!SAFE_SESSION_ID.test(ref.sessionId) || DOT_DOT.test(ref.sessionId)) {
    throw new ParamError("sessionId contains invalid characters");
  }
  return ref;
}

export function composePromptWithAttachments(promptText: string, paths: readonly string[]): string {
  const trimmed = promptText.trim();
  if (!paths.length) return promptText;
  const block = paths.join("\n");
  return trimmed ? `${trimmed}\n\n${block}` : block;
}

export function formatAttachmentStamp(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getUTCFullYear()}${pad(d.getUTCMonth() + 1)}${pad(d.getUTCDate())}-${pad(d.getUTCHours())}${pad(d.getUTCMinutes())}${pad(d.getUTCSeconds())}`;
}

export async function sessionDirHash(provider: string, sessionId: string): Promise<string> {
  const input = ENCODER.encode(`session-attachments|${provider}\u0000${sessionId}`);
  const copy = new Uint8Array(new ArrayBuffer(input.byteLength));
  copy.set(input);
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest("SHA-256", copy));
  let hex = "";
  for (let i = 0; i < 16 && i < digest.length; i += 1) hex += digest[i].toString(16).padStart(2, "0");
  return `s-${hex}`;
}

export function kindFromParams(kindRaw: string | undefined, mime: string): AttachmentKind {
  if (kindRaw === "image" || kindRaw === "file") return kindRaw;
  return mime.toLowerCase().startsWith("image/") ? "image" : "file";
}
