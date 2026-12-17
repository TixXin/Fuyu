import type { ClipboardCaptured, ClipboardChanged, ClipboardImage, ClipboardText } from "@fuyu/plugin-services";
import { ClipboardOriginals } from "./clipboardTransfer.ts";
import { ClipboardImageUploads, type CopyImageFn } from "./clipboardUpload.ts";
import { bool, integer, text } from "./model.ts";
import { surfaceError, type BuiltinSurface, type SurfaceCaller, type SurfaceHub } from "./surfaces.ts";

export const CLIPBOARD_OWNER = "builtin:clipboard";
export const CLIPBOARD_SURFACE = "clipboard";

export const RELAY_ORIGINAL_BYTES = 5 * 1024 * 1024;
export const DIRECT_ORIGINAL_BYTES = 20 * 1024 * 1024;
export const RELAY_THUMB_BYTES = 20 * 1024;
export const DIRECT_THUMB_BYTES = 256 * 1024;
export const ONE_FRAME_BYTES = 96 * 1024;
const PUSH_LOOKUP = 5;

export interface ClipboardClient {
  history(params: { limit?: number; images?: boolean }): Promise<{ items: ClipboardText[] }>;
  image(params: { id: string; size?: "thumb" | "original"; maxBytes?: number }): Promise<ClipboardImage>;
  copyText(params: { text: string }): Promise<unknown>;
  pasteText(params: { text: string; enter?: boolean }): Promise<unknown>;
  copyImage?: CopyImageFn;
  setFavorite?(params: { id: string; favorite: boolean }): Promise<unknown>;
  remove?(params: { id: string }): Promise<unknown>;
  on(event: "captured", listener: (data: ClipboardCaptured) => void): () => unknown;
  on(event: "changed", listener: (data: ClipboardChanged) => void): () => unknown;
}

type PhoneEntry = Pick<ClipboardText, "id" | "text" | "truncated" | "copiedAt" | "favorite" | "kind" | "image">;

function phoneEntry({ id, text: value, truncated, copiedAt, favorite, kind, image }: ClipboardText): PhoneEntry {
  return kind === "image" && image ? { id, text: "", truncated: false, copiedAt, favorite, kind, image } : { id, text: value, truncated, copiedAt, favorite, kind: "text" };
}

export function imageLimit(link: string | null, size: "thumb" | "original"): number {
  const relay = link === "relay" || link === null;
  if (size === "thumb") return relay ? RELAY_THUMB_BYTES : DIRECT_THUMB_BYTES;
  return relay ? RELAY_ORIGINAL_BYTES : DIRECT_ORIGINAL_BYTES;
}

function sizeOf(params: Record<string, unknown>): "thumb" | "original" {
  const size = params.size ?? "thumb";
  if (size !== "thumb" && size !== "original") throw surfaceError("BAD_PARAMS", "size must be thumb or original");
  return size;
}

const IMAGE_ERRORS: Record<string, string> = { "too-large": "TOO_LARGE", "not-found": "NOT_FOUND", masked: "NOT_FOUND" };
const MUTATION_UNSUPPORTED = new Set(["no-method", "unsupported", "not-ready", "unknown-method"]);
const MUTATION_UNAVAILABLE = new Set(["inactive", "peer-gone"]);

function translateMutationError(error: unknown, action: string): Error {
  const code = String((error as { code?: unknown })?.code ?? "");
  if (code === "not-found" || code === "masked") return surfaceError("NOT_FOUND", "that clipboard entry is gone or not shared");
  if (code === "favorite") return surfaceError("FAVORITE_PROTECTED", "unfavorite this clipboard item before removing it");
  if (MUTATION_UNSUPPORTED.has(code)) return surfaceError("UNSUPPORTED", `this Fuyu version does not support ${action} on clipboard items yet`);
  if (MUTATION_UNAVAILABLE.has(code)) return surfaceError("UNAVAILABLE", "clipboard history is switched off on the computer");
  if (code === "bad-params") return surfaceError("BAD_PARAMS", "invalid clipboard item parameters");
  return error instanceof Error && typeof (error as { code?: unknown }).code === "string" ? error : surfaceError("FAILED", (error as Error)?.message ?? `could not ${action} clipboard item`);
}

function requiredBool(params: Record<string, unknown>, key: string): boolean {
  const value = bool(params, key);
  if (value === undefined) throw surfaceError("BAD_PARAMS", `${key} must be a boolean`);
  return value;
}

async function runSetFavorite(clipboard: ClipboardClient, params: Record<string, unknown>) {
  const id = text(params, "id", 128) as string;
  const favorite = requiredBool(params, "favorite");
  if (typeof clipboard.setFavorite !== "function") throw surfaceError("UNSUPPORTED", "this Fuyu version does not support setFavorite on clipboard items yet");
  try {
    await clipboard.setFavorite({ id, favorite });
    return { ok: true, id, favorite };
  } catch (error) {
    throw translateMutationError(error, "setFavorite");
  }
}

async function runRemove(clipboard: ClipboardClient, params: Record<string, unknown>) {
  const id = text(params, "id", 128) as string;
  if (typeof clipboard.remove !== "function") throw surfaceError("UNSUPPORTED", "this Fuyu version does not support remove on clipboard items yet");
  try {
    await clipboard.remove({ id });
    return { ok: true, id };
  } catch (error) {
    throw translateMutationError(error, "remove");
  }
}

async function loadImage(clipboard: ClipboardClient, id: string, size: "thumb" | "original", maxBytes: number, chunked: boolean) {
  try {
    return await clipboard.image({ id, size, maxBytes });
  } catch (error) {
    const code = IMAGE_ERRORS[String((error as { code?: unknown })?.code)];
    if (!code) throw error;
    if (code !== "TOO_LARGE") throw surfaceError(code, "that image is gone or not shared");
    throw surfaceError(code, chunked ? `the image is over ${maxBytes} bytes for this connection; connect on the same network to fetch it` : `the image is over ${maxBytes} bytes; fetch the original with imageOpen`);
  }
}

async function fetchImage(clipboard: ClipboardClient, params: Record<string, unknown>, caller: SurfaceCaller) {
  const id = text(params, "id", 128) as string;
  const size = sizeOf(params);
  const limit = imageLimit(caller.link, size);
  const maxBytes = size === "original" ? Math.min(limit, ONE_FRAME_BYTES) : limit;
  const { id: found, mime, width, height, bytes, data } = await loadImage(clipboard, id, size, maxBytes, maxBytes === limit);
  return { id: found, size, mime, width, height, bytes, data };
}

export function clipboardOriginals(clipboard: ClipboardClient, now: () => number = Date.now): ClipboardOriginals {
  return new ClipboardOriginals(
    (id, maxBytes) => loadImage(clipboard, id, "original", maxBytes, true),
    (link) => imageLimit(link, "original"),
    now,
  );
}

export function clipboardUploads(clipboard: ClipboardClient, now: () => number = Date.now): ClipboardImageUploads {
  const copyImage: CopyImageFn | null = typeof clipboard.copyImage === "function" ? (params) => clipboard.copyImage!(params) : null;
  return new ClipboardImageUploads(copyImage, (link) => imageLimit(link, "original"), now);
}

export function clipboardSurface(
  clipboard: ClipboardClient,
  originals: ClipboardOriginals = clipboardOriginals(clipboard),
  uploads?: ClipboardImageUploads,
  now: () => number = Date.now,
): BuiltinSurface {
  const imageUploads = uploads ?? clipboardUploads(clipboard, now);
  return {
    plugin: CLIPBOARD_OWNER,
    surface: CLIPBOARD_SURFACE,
    title: { "zh-CN": "剪贴板", en: "Clipboard" },
    card: null,
    events: ["captured", "changed"],
    methods: {
      history: {
        level: "read",
        async run(params, caller) {
          const limit = integer(params, "limit", 1, 50, true);
          const { items } = await clipboard.history(limit === undefined ? { images: true } : { limit, images: true });
          const shown = items.filter((item) => item.masked !== true);
          return { items: shown.map(phoneEntry), hidden: items.length - shown.length, maxImageBytes: imageLimit(caller.link, "original") };
        },
      },
      image: {
        level: "read",
        run: (params, caller) => fetchImage(clipboard, params, caller),
      },
      imageOpen: {
        level: "read",
        run: (params, caller) => originals.start(params, caller),
      },
      imageChunk: {
        level: "read",
        stream: true,
        run: (params, caller) => originals.chunk(params, caller),
      },
      imageDone: {
        level: "read",
        stream: true,
        run: (params, caller) => originals.done(params, caller),
      },
      imagePut: {
        level: "write",
        bucket: "discrete",
        run: (params, caller) => imageUploads.start(params, caller),
      },
      imagePutChunk: {
        level: "write",
        stream: true,
        run: (params, caller) => imageUploads.chunk(params, caller),
      },
      imagePutDone: {
        level: "write",
        stream: true,
        run: (params, caller) => imageUploads.done(params, caller),
      },
      imagePutCancel: {
        level: "write",
        stream: true,
        run: (params, caller) => imageUploads.cancel(params, caller),
      },
      copyText: {
        level: "write",
        bucket: "discrete",
        run: (params) => clipboard.copyText({ text: text(params, "text", 32_768) as string }),
      },
      setFavorite: {
        level: "write",
        bucket: "discrete",
        run: (params) => runSetFavorite(clipboard, params),
      },
      remove: {
        level: "write",
        bucket: "discrete",
        run: (params) => runRemove(clipboard, params),
      },
      pasteText: {
        level: "control",
        bucket: "discrete",
        run: (params) => clipboard.pasteText({ text: text(params, "text", 32_768) as string, enter: bool(params, "enter") === true }),
      },
    },
  };
}

async function newEntry(clipboard: ClipboardClient, id: string): Promise<PhoneEntry | null> {
  const { items } = await clipboard.history({ limit: PUSH_LOOKUP, images: true });
  const item = items.find((entry) => entry.id === id);
  return item && item.masked !== true ? phoneEntry(item) : null;
}

export function forwardClipboard(clipboard: ClipboardClient, hub: SurfaceHub): () => unknown {
  const offCaptured = clipboard.on("captured", (data) => {
    if (data.masked || (data.kind !== "text" && data.kind !== "image")) return;
    if (!hub.watched(CLIPBOARD_OWNER, CLIPBOARD_SURFACE)) return;
    const base = { id: data.id, kind: data.kind, copiedAt: data.copiedAt, bytes: data.bytes };
    void newEntry(clipboard, data.id)
      .catch(() => null)
      .then((item) => hub.publish(CLIPBOARD_OWNER, CLIPBOARD_SURFACE, "captured", item ? { ...base, item } : base));
  });
  let offChanged: (() => unknown) | null = null;
  try {
    offChanged = clipboard.on("changed", (data) => {
      if (!hub.watched(CLIPBOARD_OWNER, CLIPBOARD_SURFACE)) return;
      const at = typeof data?.at === "number" && Number.isFinite(data.at) ? data.at : Date.now();
      void hub.publish(CLIPBOARD_OWNER, CLIPBOARD_SURFACE, "changed", { at });
    });
  } catch {
    offChanged = null;
  }
  return () => {
    void offCaptured();
    void offChanged?.();
  };
}
