import { fromBase64Url, randomBytes, toBase64Url } from "../../../../../packages/mobile-client/src/index.mjs";
import { inspectImageBytes, MAX_UPLOAD_IMAGE_PIXELS, MAX_UPLOAD_IMAGE_SIDE, toBase64, type AllowedImageMime } from "./imageInspect.ts";
import { integer, text } from "./model.ts";
import { CHUNK_BYTES, IDLE_MS, MAX_PER_DEVICE, paceFor } from "./shelfTransfer.ts";
import { surfaceError, type SurfaceCaller } from "./surfaces.ts";

type Params = Record<string, unknown>;
const CHUNK_TEXT = Math.ceil((CHUNK_BYTES * 4) / 3) + 4;
const ALLOWED_MIMES: readonly AllowedImageMime[] = ["image/png", "image/jpeg"];
const UNSUPPORTED_CODES = new Set(["no-method", "unsupported", "not-ready", "unknown-method"]);
const UNAVAILABLE_CODES = new Set(["inactive", "peer-gone"]);

export type CopyImageFn = (params: {
  data: string;
  mime: AllowedImageMime;
  width: number;
  height: number;
}) => Promise<{ ok?: boolean; id?: string; width?: number; height?: number }>;

interface ImageUpload {
  id: string;
  deviceId: string;
  mime: AllowedImageMime;
  bytes: number;
  received: number;
  next: number;
  buffer: Uint8Array;
  touched: number;
}

const gone = () => surfaceError("NOT_FOUND", "that image upload is over or belongs to another phone");
const busy = () => surfaceError("BUSY", `at most ${MAX_PER_DEVICE} transfers per phone at once`);
const tooLarge = (limit: number) => surfaceError("TOO_LARGE", `the image is over ${limit} bytes for this connection; connect on the same network to send it`);

function mimeOf(params: Params): AllowedImageMime {
  const value = text(params, "mime", 32) as string;
  const matched = ALLOWED_MIMES.find((item) => item === value);
  if (!matched) throw surfaceError("BAD_PARAMS", "mime must be image/png or image/jpeg");
  return matched;
}

function translateCopyError(error: unknown): Error {
  const code = String((error as { code?: unknown })?.code ?? "");
  if (UNSUPPORTED_CODES.has(code)) return surfaceError("UNSUPPORTED", "this Fuyu version does not support sending images to the clipboard yet");
  if (UNAVAILABLE_CODES.has(code)) return surfaceError("UNAVAILABLE", "clipboard history is switched off on the computer");
  if (code === "too-large") return surfaceError("TOO_LARGE", "the image is too large for the computer clipboard");
  if (code === "bad-params") return surfaceError("BAD_PARAMS", "the computer rejected the image data");
  return error instanceof Error && typeof (error as { code?: unknown }).code === "string" ? error : surfaceError("FAILED", (error as Error)?.message ?? "could not copy the image");
}

export class ClipboardImageUploads {
  readonly open = new Map<string, ImageUpload>();
  private readonly copyImage: CopyImageFn | null;
  private readonly limit: (link: string | null) => number;
  private readonly now: () => number;

  constructor(copyImage: CopyImageFn | null, limit: (link: string | null) => number, now: () => number = Date.now) {
    this.copyImage = copyImage;
    this.limit = limit;
    this.now = now;
  }

  private count(deviceId: string): number {
    this.sweep();
    return [...this.open.values()].filter((item) => item.deviceId === deviceId).length;
  }

  private find(params: Params, caller: SurfaceCaller): ImageUpload {
    const found = this.open.get(text(params, "upload", 64) as string);
    if (!found || found.deviceId !== caller.deviceId) throw gone();
    const limit = this.limit(caller.link);
    if (found.bytes > limit) {
      this.open.delete(found.id);
      throw tooLarge(limit);
    }
    found.touched = this.now();
    return found;
  }

  start(params: Params, caller: SurfaceCaller) {
    const mime = mimeOf(params);
    const bytes = integer(params, "bytes", 1, Number.MAX_SAFE_INTEGER) as number;
    const width = integer(params, "width", 1, MAX_UPLOAD_IMAGE_SIDE, true);
    const height = integer(params, "height", 1, MAX_UPLOAD_IMAGE_SIDE, true);
    if (width !== undefined && height !== undefined && width * height > MAX_UPLOAD_IMAGE_PIXELS) {
      throw surfaceError("BAD_PARAMS", "image dimensions exceed the upload decode limit");
    }
    const limit = this.limit(caller.link);
    if (bytes > limit) throw tooLarge(limit);
    if (this.count(caller.deviceId) >= MAX_PER_DEVICE) throw busy();
    const id = toBase64Url(randomBytes(12));
    this.open.set(id, { id, deviceId: caller.deviceId, mime, bytes, received: 0, next: 0, buffer: new Uint8Array(bytes), touched: this.now() });
    return { upload: id, chunkBytes: CHUNK_BYTES, chunks: Math.ceil(bytes / CHUNK_BYTES), paceMs: paceFor(caller.link), maxBytes: limit };
  }

  chunk(params: Params, caller: SurfaceCaller) {
    const item = this.find(params, caller);
    const index = integer(params, "index", 0, Number.MAX_SAFE_INTEGER) as number;
    if (index !== item.next) throw surfaceError("BAD_PARAMS", `expected chunk ${item.next}`);
    let data: Uint8Array;
    try {
      data = fromBase64Url(text(params, "data", CHUNK_TEXT) as string);
    } catch {
      throw surfaceError("BAD_PARAMS", "data must be base64url");
    }
    const want = Math.min(CHUNK_BYTES, item.bytes - item.received);
    if (data.length !== want) throw surfaceError("BAD_PARAMS", `chunk ${index} must hold ${want} bytes`);
    item.buffer.set(data, item.received);
    item.received += data.length;
    item.next += 1;
    return { received: item.received, paceMs: paceFor(caller.link) };
  }

  async done(params: Params, caller: SurfaceCaller) {
    const item = this.find(params, caller);
    if (item.received !== item.bytes) throw surfaceError("BAD_PARAMS", `only ${item.received} of ${item.bytes} bytes arrived`);
    this.open.delete(item.id);
    const inspected = inspectImageBytes(item.buffer, item.mime, MAX_UPLOAD_IMAGE_SIDE, MAX_UPLOAD_IMAGE_PIXELS);
    if (!inspected) throw surfaceError("BAD_PARAMS", "uploaded data must be a valid PNG or JPEG within the decode limit");
    if (!this.copyImage) throw surfaceError("UNSUPPORTED", "this Fuyu version does not support sending images to the clipboard yet");
    try {
      const result = await this.copyImage({ data: toBase64(item.buffer), mime: inspected.mime, width: inspected.width, height: inspected.height });
      const width = typeof result?.width === "number" && Number.isInteger(result.width) && result.width > 0 ? result.width : inspected.width;
      const height = typeof result?.height === "number" && Number.isInteger(result.height) && result.height > 0 ? result.height : inspected.height;
      return { ok: true, ...(typeof result?.id === "string" && result.id ? { id: result.id } : {}), width, height, bytes: item.bytes };
    } catch (error) {
      throw translateCopyError(error);
    }
  }

  cancel(params: Params, caller: SurfaceCaller) {
    const item = this.open.get(text(params, "upload", 64) as string);
    if (item && item.deviceId === caller.deviceId) this.open.delete(item.id);
    return { cancelled: true };
  }

  sweep(): void {
    const cutoff = this.now() - IDLE_MS;
    for (const item of [...this.open.values()]) if (item.touched < cutoff) this.open.delete(item.id);
  }

  stop(): void {
    this.open.clear();
  }
}
