import type { ClipAllowed } from "./clipboardSurface.ts";
import type { LinkKind } from "./client.ts";
import type { SendMethods } from "./fileTransfer.ts";

export const CLIP_IMAGE_MAX_SIDE = 16_384;
export const CLIP_IMAGE_MAX_PIXELS = 64_000_000;
export const CLIP_IMAGE_DIRECT_MAX_BYTES = 20 * 1024 * 1024;
export const CLIP_IMAGE_RELAY_MAX_BYTES = 5 * 1024 * 1024;

export const CLIP_IMAGE_SEND_METHODS: SendMethods = {
  start: "imagePut",
  chunk: "imagePutChunk",
  done: "imagePutDone",
  cancel: "imagePutCancel",
};

export type ClipboardImageMime = "image/png" | "image/jpeg";

export type PickedImageValidation =
  | { ok: true; mime: ClipboardImageMime }
  | { ok: false; reason: "unsupportedFormat" | "empty" | "tooLarge" | "tooWide" };

export type ClipImageErrorKey =
  | "clipImageTooLarge"
  | "clipNotGranted"
  | "clipImageBusy"
  | "clipFeatureUnsupported"
  | "clipImageInvalid"
  | "filesOffline"
  | "clipFailed";

export function clipboardImageLimit(serverMaxBytes: number | null, link: LinkKind | null): number {
  if (typeof serverMaxBytes === "number" && Number.isInteger(serverMaxBytes) && serverMaxBytes > 0) return serverMaxBytes;
  return link === "lan" || link === "tailscale" ? CLIP_IMAGE_DIRECT_MAX_BYTES : CLIP_IMAGE_RELAY_MAX_BYTES;
}

export function normalizePickedImageMime(mimeType: string | null | undefined, fileName: string | null | undefined, uri: string): ClipboardImageMime | null {
  const clean = typeof mimeType === "string" ? mimeType.trim().toLowerCase() : "";
  if (clean === "image/png") return "image/png";
  if (clean === "image/jpeg" || clean === "image/jpg") return "image/jpeg";
  if (clean) return null;
  const candidate = (fileName || uri || "").split(/[?#]/)[0].toLowerCase();
  if (candidate.endsWith(".png")) return "image/png";
  if (candidate.endsWith(".jpg") || candidate.endsWith(".jpeg")) return "image/jpeg";
  return null;
}

function u16(bytes: Uint8Array, offset: number): number {
  return ((bytes[offset] ?? 0) << 8) | (bytes[offset + 1] ?? 0);
}

function u32(bytes: Uint8Array, offset: number): number {
  return (((bytes[offset] ?? 0) << 24) | ((bytes[offset + 1] ?? 0) << 16) | ((bytes[offset + 2] ?? 0) << 8) | (bytes[offset + 3] ?? 0)) >>> 0;
}

export function readImageHeaderDimensions(bytes: Uint8Array): { width: number; height: number; mime: ClipboardImageMime } | null {
  if (bytes.length >= 24 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47 && bytes[12] === 0x49 && bytes[13] === 0x48 && bytes[14] === 0x44 && bytes[15] === 0x52) {
    const width = u32(bytes, 16);
    const height = u32(bytes, 20);
    return width && height ? { width, height, mime: "image/png" } : null;
  }
  if (bytes.length >= 4 && bytes[0] === 0xff && bytes[1] === 0xd8) {
    let offset = 2;
    while (offset + 4 <= bytes.length) {
      while (offset < bytes.length && bytes[offset] === 0xff) offset += 1;
      if (offset >= bytes.length) return null;
      const marker = bytes[offset++];
      if (marker === 0xd9 || marker === 0xda) return null;
      if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
      if (offset + 2 > bytes.length) return null;
      const length = u16(bytes, offset);
      if (length < 2 || offset + length > bytes.length) return null;
      if ((marker >= 0xc0 && marker <= 0xc3) || (marker >= 0xc5 && marker <= 0xc7) || (marker >= 0xc9 && marker <= 0xcb) || (marker >= 0xcd && marker <= 0xcf)) {
        if (length < 7) return null;
        const height = u16(bytes, offset + 3);
        const width = u16(bytes, offset + 5);
        return width && height ? { width, height, mime: "image/jpeg" } : null;
      }
      offset += length;
    }
  }
  return null;
}

export function validatePickedImage(
  meta: { mime: string | null; bytes: number; width: number; height: number },
  maxBytes: number,
  maxSide = CLIP_IMAGE_MAX_SIDE,
  maxPixels = CLIP_IMAGE_MAX_PIXELS,
): PickedImageValidation {
  if (meta.mime !== "image/png" && meta.mime !== "image/jpeg") return { ok: false, reason: "unsupportedFormat" };
  if (!Number.isInteger(meta.bytes) || meta.bytes <= 0) return { ok: false, reason: "empty" };
  if (meta.bytes > maxBytes) return { ok: false, reason: "tooLarge" };
  if ((meta.width > 0 && meta.width > maxSide) || (meta.height > 0 && meta.height > maxSide)) return { ok: false, reason: "tooWide" };
  if (meta.width > 0 && meta.height > 0 && meta.width * meta.height > maxPixels) return { ok: false, reason: "tooWide" };
  return { ok: true, mime: meta.mime };
}

export function canSendClipboardImage(allowed: ClipAllowed | null, online: boolean, methods: readonly string[] | null): boolean {
  if (!online || !allowed?.write) return false;
  return Array.isArray(methods) && methods.includes("imagePut") && methods.includes("imagePutChunk") && methods.includes("imagePutDone");
}

export function clipImageErrorKey(code: string): ClipImageErrorKey {
  if (code === "TOO_LARGE") return "clipImageTooLarge";
  if (code === "NOT_GRANTED") return "clipNotGranted";
  if (code === "BUSY" || code === "RATE_LIMITED") return "clipImageBusy";
  if (code === "UNSUPPORTED" || code === "NOT_DECLARED" || code === "METHOD_NOT_FOUND" || code === "UNKNOWN_METHOD") return "clipFeatureUnsupported";
  if (code === "BAD_PARAMS") return "clipImageInvalid";
  if (code === "NO_LINK" || code === "TIMEOUT" || code === "CLOSED") return "filesOffline";
  return "clipFailed";
}
