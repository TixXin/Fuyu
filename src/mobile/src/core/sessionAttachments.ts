import type { LinkKind } from "./client.ts";
import { sendFile, type Abort, type Progress, type SendMethods, type ShelfCall, type Source, type Wait } from "./fileTransfer.ts";

export const ATTACHMENT_MAX_COUNT = 5;
export const ATTACHMENT_DIRECT_MAX_BYTES = 20 * 1024 * 1024;
export const ATTACHMENT_RELAY_MAX_BYTES = 5 * 1024 * 1024;
export const ATTACHMENT_IMAGE_MAX_SIDE = 2048;
export const ATTACHMENT_IMAGE_JPEG_QUALITY = 0.85;

export const ATTACHMENT_UPLOAD_METHODS: SendMethods = {
  start: "control.uploadStart",
  chunk: "control.uploadChunk",
  done: "control.uploadDone",
  cancel: "control.uploadCancel",
};

const REQUIRED_METHODS = [
  "control.uploadStart",
  "control.uploadChunk",
  "control.uploadDone",
  "control.uploadCancel",
] as const;

export type AttachmentKind = "image" | "file";

export type DraftAttachment = {
  id: string;
  uri: string;
  name: string;
  bytes: number;
  mime: string;
  kind: AttachmentKind;
  width?: number;
  height?: number;
};

export type OutboxAttachment = {
  id: string;
  uri: string;
  name: string;
  bytes: number;
  mime: string;
  kind: AttachmentKind;
  uploadedId?: string;
};

export type ImageResizeInput = {
  uri: string;
  name: string;
  mime: string;
  width: number;
  height: number;
  maxSide: number;
  quality?: number;
  convertToJpeg: boolean;
};

export type ImageResizeResult = {
  uri: string;
  name: string;
  mime: string;
  bytes: number;
  width: number;
  height: number;
};

export type ImageResizer = (input: ImageResizeInput) => Promise<ImageResizeResult>;

export type PrepareAttachmentOptions = {
  maxSide?: number;
  quality?: number;
  maxBytes?: number;
  forceIfUnknownDimensions?: boolean;
  cleanupUri?: (uri: string) => void;
};

export type PickerFailureStatus = "cancelled" | "photoDenied" | "cameraDenied" | "cameraUnavailable" | "failed";

export function supportsSessionAttachments(about: { methods?: string[] } | null | undefined): boolean {
  if (!about || !Array.isArray(about.methods)) return false;
  return REQUIRED_METHODS.every((method) => about.methods?.includes(method));
}

export function canShowAttachmentEntry(input: {
  online: boolean;
  demo: boolean;
  canCompose: boolean;
  legacyDisabled: boolean;
  about: { methods?: string[] } | null | undefined;
  rememberedSupport?: boolean | null;
}): boolean {
  if (!input.canCompose || input.legacyDisabled) return false;
  if (input.about && Array.isArray(input.about.methods)) {
    return supportsSessionAttachments(input.about);
  }
  if (!input.online && input.rememberedSupport === true) return true;
  return false;
}

export function attachmentByteLimit(link: LinkKind | null): number {
  if (link === "relay") return ATTACHMENT_RELAY_MAX_BYTES;
  return ATTACHMENT_DIRECT_MAX_BYTES;
}

export function isHeicAttachment(mime: string | null | undefined, name: string | null | undefined, uri: string): boolean {
  const cleanMime = typeof mime === "string" ? mime.trim().toLowerCase() : "";
  if (cleanMime === "image/heic" || cleanMime === "image/heif") return true;
  const candidate = (name || uri || "").split(/[?#]/)[0].toLowerCase();
  return candidate.endsWith(".heic") || candidate.endsWith(".heif");
}

export function isImageAttachment(mime: string | null | undefined, name: string | null | undefined, uri: string): boolean {
  const cleanMime = typeof mime === "string" ? mime.trim().toLowerCase() : "";
  if (cleanMime.startsWith("image/")) return true;
  const candidate = (name || uri || "").split(/[?#]/)[0].toLowerCase();
  return /\.(png|jpe?g|webp|gif|heic|heif|bmp)$/.test(candidate);
}

export function isGifAttachment(mime: string | null | undefined, name: string | null | undefined, uri: string): boolean {
  const cleanMime = typeof mime === "string" ? mime.trim().toLowerCase() : "";
  if (cleanMime === "image/gif") return true;
  const candidate = (name || uri || "").split(/[?#]/)[0].toLowerCase();
  return candidate.endsWith(".gif");
}

export function replaceFileExtension(name: string, ext: string): string {
  const cleanExt = ext.startsWith(".") ? ext : `.${ext}`;
  const trimmed = name.trim() || "photo";
  const dot = trimmed.lastIndexOf(".");
  if (dot > 0 && dot < trimmed.length - 1 && !trimmed.slice(dot + 1).includes("/")) {
    return `${trimmed.slice(0, dot)}${cleanExt}`;
  }
  return `${trimmed}${cleanExt}`;
}

export function classifyPickerError(choice: "album" | "camera" | "file", error: unknown): PickerFailureStatus {
  const code = typeof (error as { code?: unknown } | null)?.code === "string" ? String((error as { code: string }).code) : "";
  const message = typeof (error as { message?: unknown } | null)?.message === "string" ? String((error as { message: string }).message) : "";
  const combined = `${code} ${message}`.toLowerCase();
  if (/\bcancel(l)?ed\b|err_canceled|user_canceled/.test(combined)) return "cancelled";
  if (/permission|denied|not authorized|unauthorized|access.*restrict/.test(combined)) {
    if (choice === "camera") return "cameraDenied";
    if (choice === "album") return "photoDenied";
  }
  if (choice === "camera" && /simulator|not available|no camera|unavailable|camera.*missing/.test(combined)) {
    return "cameraUnavailable";
  }
  return "failed";
}

export function computeScaledDimensions(
  width: number,
  height: number,
  maxSide = ATTACHMENT_IMAGE_MAX_SIDE,
): { width: number; height: number; scaled: boolean } {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
    return { width: 0, height: 0, scaled: false };
  }
  const longest = Math.max(width, height);
  if (longest <= maxSide) return { width: Math.round(width), height: Math.round(height), scaled: false };
  const ratio = maxSide / longest;
  return {
    width: Math.max(1, Math.round(width * ratio)),
    height: Math.max(1, Math.round(height * ratio)),
    scaled: true,
  };
}

export async function preparePickedAttachment(
  raw: DraftAttachment,
  resizer?: ImageResizer,
  options: PrepareAttachmentOptions = {},
): Promise<DraftAttachment> {
  if (raw.kind !== "image" || !resizer) return raw;
  if (isGifAttachment(raw.mime, raw.name, raw.uri)) return raw;
  const maxSide = options.maxSide ?? ATTACHMENT_IMAGE_MAX_SIDE;
  const quality = options.quality ?? ATTACHMENT_IMAGE_JPEG_QUALITY;
  const heic = isHeicAttachment(raw.mime, raw.name, raw.uri);
  const hasDims = typeof raw.width === "number" && raw.width > 0 && typeof raw.height === "number" && raw.height > 0;
  const scaled = hasDims ? computeScaledDimensions(raw.width!, raw.height!, maxSide) : { width: 0, height: 0, scaled: false };
  const overBytes = typeof options.maxBytes === "number" && options.maxBytes > 0 && raw.bytes > options.maxBytes;
  const probeUnknown = !hasDims && options.forceIfUnknownDimensions !== false;
  if (!heic && !scaled.scaled && !overBytes && !probeUnknown) return raw;
  try {
    const next = await resizer({
      uri: raw.uri,
      name: raw.name,
      mime: raw.mime,
      width: raw.width ?? 0,
      height: raw.height ?? 0,
      maxSide,
      quality,
      convertToJpeg: true,
    });
    if (next.uri === raw.uri) {
      return {
        ...raw,
        ...(next.width > 0 ? { width: next.width } : {}),
        ...(next.height > 0 ? { height: next.height } : {}),
        ...(next.bytes >= 0 ? { bytes: next.bytes } : {}),
      };
    }
    if (!Number.isInteger(next.bytes) || next.bytes < 0) {
      if (next.uri !== raw.uri) options.cleanupUri?.(next.uri);
      return raw;
    }
    const likelyScaled = !hasDims && (next.width >= maxSide || next.height >= maxSide);
    const keepResized = heic || scaled.scaled || likelyScaled || raw.bytes <= 0 || next.bytes < raw.bytes;
    if (!keepResized) {
      options.cleanupUri?.(next.uri);
      return {
        ...raw,
        ...(next.width > 0 ? { width: next.width } : {}),
        ...(next.height > 0 ? { height: next.height } : {}),
      };
    }
    return {
      ...raw,
      uri: next.uri,
      name: next.name,
      mime: next.mime,
      bytes: next.bytes,
      width: next.width,
      height: next.height,
    };
  } catch {
    return raw;
  }
}

export type AddAttachmentsResult = {
  accepted: DraftAttachment[];
  rejectedTooLarge: DraftAttachment | null;
  rejectedUnreadable: DraftAttachment | null;
  overflowed: boolean;
};

export function findOversizedAttachment(items: readonly DraftAttachment[], maxBytes: number): DraftAttachment | null {
  for (const item of items) {
    if (Number.isInteger(item.bytes) && item.bytes > maxBytes) return item;
  }
  return null;
}

export function validateAttachmentsToAdd(
  existing: readonly DraftAttachment[],
  incoming: readonly DraftAttachment[],
  maxBytes: number,
): AddAttachmentsResult {
  const accepted: DraftAttachment[] = [];
  let rejectedTooLarge: DraftAttachment | null = null;
  let rejectedUnreadable: DraftAttachment | null = null;
  let overflowed = false;
  let remaining = Math.max(0, ATTACHMENT_MAX_COUNT - existing.length);

  for (const item of incoming) {
    if (remaining <= 0) {
      overflowed = true;
      break;
    }
    if (!Number.isInteger(item.bytes) || item.bytes < 0) {
      rejectedUnreadable ??= item;
      continue;
    }
    if (item.bytes > maxBytes) {
      rejectedTooLarge ??= item;
      continue;
    }
    accepted.push(item);
    remaining -= 1;
  }

  return { accepted, rejectedTooLarge, rejectedUnreadable, overflowed };
}

export type AttachmentErrorKey =
  | "attachErrTooLargeRelay"
  | "attachErrTooLargeDirect"
  | "attachErrQuota"
  | "attachErrBusy"
  | "attachErrOldDesktop"
  | "attachErrExpired"
  | "attachErrMissingLocal"
  | "filesOffline"
  | "attachErrFailed";

export function attachmentErrorKey(code: string, link: LinkKind | null = null): AttachmentErrorKey {
  if (code === "TOO_LARGE") return link === "relay" ? "attachErrTooLargeRelay" : "attachErrTooLargeDirect";
  if (code === "QUOTA_EXCEEDED") return "attachErrQuota";
  if (code === "BUSY" || code === "RATE_LIMITED") return "attachErrBusy";
  if (code === "UNKNOWN_METHOD" || code === "METHOD_NOT_FOUND" || code === "NOT_DECLARED" || code === "UNSUPPORTED") {
    return "attachErrOldDesktop";
  }
  if (code === "ATTACHMENT_EXPIRED" || code === "ATTACHMENT_NOT_FOUND") return "attachErrExpired";
  if (code === "LOCAL_FILE_MISSING") return "attachErrMissingLocal";
  if (code === "NO_LINK" || code === "DISCONNECTED" || code === "TIMEOUT" || code === "CLOSED") return "filesOffline";
  return "attachErrFailed";
}

export async function uploadSessionAttachment(
  call: ShelfCall,
  ref: { provider: string; sessionId: string },
  source: Source,
  meta: { mime: string; kind: AttachmentKind },
  options: { onProgress?: Progress; abort?: Abort; wait?: Wait; now?: () => number } = {},
): Promise<{ id: string; name: string; bytes: number }> {
  const sent = await sendFile(call, source, {
    ...options,
    methods: ATTACHMENT_UPLOAD_METHODS,
    startParams: {
      provider: ref.provider,
      sessionId: ref.sessionId,
      name: source.name,
      bytes: source.bytes,
      mime: meta.mime,
      kind: meta.kind,
    },
  });
  if (!sent || !sent.id) {
    throw Object.assign(new Error("upload completed without an attachment id"), { code: "FAILED" });
  }
  return { id: sent.id, name: sent.name, bytes: sent.size };
}
