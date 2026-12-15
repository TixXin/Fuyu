export type AllowedImageMime = "image/png" | "image/jpeg";

export interface InspectedImage {
  mime: AllowedImageMime;
  width: number;
  height: number;
}

export const MAX_IMAGE_SIDE = 4096;
export const MAX_UPLOAD_IMAGE_SIDE = 16_384;
export const MAX_UPLOAD_IMAGE_PIXELS = 64_000_000;

const PNG_MAGIC = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

function readU16BE(bytes: Uint8Array, offset: number): number {
  return ((bytes[offset] ?? 0) << 8) | (bytes[offset + 1] ?? 0);
}

function readU32BE(bytes: Uint8Array, offset: number): number {
  return (((bytes[offset] ?? 0) << 24) | ((bytes[offset + 1] ?? 0) << 16) | ((bytes[offset + 2] ?? 0) << 8) | (bytes[offset + 3] ?? 0)) >>> 0;
}

function isPng(bytes: Uint8Array): boolean {
  if (bytes.length < 24) return false;
  for (let i = 0; i < PNG_MAGIC.length; i += 1) if (bytes[i] !== PNG_MAGIC[i]) return false;
  return bytes[12] === 0x49 && bytes[13] === 0x48 && bytes[14] === 0x44 && bytes[15] === 0x52;
}

function inspectPng(bytes: Uint8Array): InspectedImage | null {
  if (!isPng(bytes)) return null;
  const width = readU32BE(bytes, 16);
  const height = readU32BE(bytes, 20);
  if (!width || !height) return null;
  return { mime: "image/png", width, height };
}

function isSofMarker(marker: number): boolean {
  return (marker >= 0xc0 && marker <= 0xc3) || (marker >= 0xc5 && marker <= 0xc7) || (marker >= 0xc9 && marker <= 0xcb) || (marker >= 0xcd && marker <= 0xcf);
}

function inspectJpeg(bytes: Uint8Array): InspectedImage | null {
  if (bytes.length < 4 || bytes[0] !== 0xff || bytes[1] !== 0xd8) return null;
  let offset = 2;
  while (offset + 4 <= bytes.length) {
    while (offset < bytes.length && bytes[offset] === 0xff) offset += 1;
    if (offset >= bytes.length) return null;
    const marker = bytes[offset++];
    if (marker === 0xd9 || marker === 0xda) return null;
    if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
    if (offset + 2 > bytes.length) return null;
    const length = readU16BE(bytes, offset);
    if (length < 2 || offset + length > bytes.length) return null;
    if (isSofMarker(marker)) {
      if (length < 7) return null;
      const height = readU16BE(bytes, offset + 3);
      const width = readU16BE(bytes, offset + 5);
      if (!width || !height) return null;
      return { mime: "image/jpeg", width, height };
    }
    offset += length;
  }
  return null;
}

export function inspectImageBytes(
  bytes: Uint8Array,
  expectedMime: AllowedImageMime,
  maxSide = MAX_IMAGE_SIDE,
  maxPixels = MAX_UPLOAD_IMAGE_PIXELS,
): InspectedImage | null {
  const inspected = expectedMime === "image/png" ? inspectPng(bytes) : inspectJpeg(bytes);
  if (!inspected) return null;
  if (inspected.width > maxSide || inspected.height > maxSide) return null;
  if (inspected.width * inspected.height > maxPixels) return null;
  return inspected;
}

export function toBase64(bytes: Uint8Array): string {
  const buf = (globalThis as { Buffer?: { from(data: Uint8Array): { toString(encoding: string): string } } }).Buffer;
  if (buf) return buf.from(bytes).toString("base64");
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) binary += String.fromCharCode(bytes[i]);
  return btoa(binary);
}
