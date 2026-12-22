import { clipboardActionsV1, clipboardV1 } from "@fuyu/plugin-services";
import { createClipboardActionSeam } from "./actionSeam.mjs";
import { clipboardActionsService } from "./actionService.mjs";
import { clipboardSearchSource } from "./searchSource.mjs";
import { PASTE_PERMISSION, READ_PERMISSION, requireClipboardGrant } from "./readGate.mjs";
import {
  copyImageParamsOf,
  removeParamsOf,
  requireClipboardWriteAccess,
  serviceCopiedImage,
  setFavoriteParamsOf,
  windowWriteForbidden,
} from "./writeGate.mjs";

export { copyImageParamsOf, removeParamsOf, setFavoriteParamsOf, windowWriteForbidden };

export const name = "clipboard";

export const MAX_LIMIT = 50;

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const RICH_PERMISSION = "clipboard:rich";
const PASSED = new Set(["bad-params", "timeout", "peer-gone", "not-found", "masked", "too-large", "favorite"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function clipboardError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function fromRust(error) {
  const reason = typeof error?.code === "string" ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "peer-gone" : "failed";
  const data = { reason };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return clipboardError(code, String(error?.message ?? error), data);
}

export const MAX_IMAGE_BYTES = 20 * 1024 * 1024;

export function limitOf(params) {
  if (params === undefined || params === null) return undefined;
  const limit = isObject(params) && Object.keys(params).every((key) => key === "limit" || key === "images" || key === "includeRich") ? params.limit : null;
  if (limit === undefined) return undefined;
  if (!Number.isInteger(limit) || limit < 1 || limit > MAX_LIMIT) {
    throw clipboardError("bad-params", `clipboard/v1 history takes { limit?: number, images?: boolean, includeRich?: boolean } with a whole number from 1 to ${MAX_LIMIT}`);
  }
  return limit;
}

export function imagesOf(params) {
  const images = isObject(params) ? params.images : undefined;
  if (images !== undefined && typeof images !== "boolean") throw clipboardError("bad-params", "clipboard/v1 history takes images as a boolean");
  return images === true;
}

export function includeRichOf(params) {
  const includeRich = isObject(params) ? params.includeRich : undefined;
  if (includeRich !== undefined && typeof includeRich !== "boolean") throw clipboardError("bad-params", "clipboard/v1 history takes includeRich as a boolean");
  return includeRich === true;
}

function checkRichPermission(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!pluginId) return;
  const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const meta = entry?.options?.[SOURCE] ?? null;
  if (meta?.source === "builtin") return;
  if (caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted") {
    throw clipboardError("forbidden", "a plugin installed by hand cannot read rich clipboard history; install it from the market or trust it on the plugins page");
  }
  const declared = Array.isArray(meta?.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(entry?.options?.permissions)
      ? entry.options.permissions
      : [];
  if (!declared.includes(RICH_PERMISSION)) {
    throw clipboardError("permission-undeclared", `clipboard/v1 history({ includeRich: true }) requires "${RICH_PERMISSION}" in fuyu.permissions`, { permission: RICH_PERMISSION });
  }
}

export function imageParamsOf(params) {
  const keys = ["id", "size", "maxBytes"];
  const ok =
    isObject(params) &&
    Object.keys(params).every((key) => keys.includes(key)) &&
    typeof params.id === "string" &&
    params.id !== "" &&
    (params.size === undefined || params.size === "thumb" || params.size === "original") &&
    (params.maxBytes === undefined || (Number.isInteger(params.maxBytes) && params.maxBytes >= 1024 && params.maxBytes <= MAX_IMAGE_BYTES));
  if (!ok) throw clipboardError("bad-params", `clipboard/v1 image takes { id: string, size?: "thumb" | "original", maxBytes?: number } with maxBytes from 1024 to ${MAX_IMAGE_BYTES}`);
  return { id: params.id, size: params.size ?? "thumb", maxBytes: params.maxBytes ?? MAX_IMAGE_BYTES };
}

export function copyParamsOf(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => key === "text") || typeof params.text !== "string" || params.text.trim() === "") {
    throw clipboardError("bad-params", "clipboard/v1 copyText takes { text: string } with non-empty text");
  }
  return { text: params.text };
}

export function pasteParamsOf(params) {
  if (
    !isObject(params) ||
    !Object.keys(params).every((key) => key === "text" || key === "enter") ||
    typeof params.text !== "string" ||
    params.text === "" ||
    (params.enter !== undefined && typeof params.enter !== "boolean")
  ) {
    throw clipboardError("bad-params", "clipboard/v1 pasteText takes { text: string, enter?: boolean } with non-empty text");
  }
  return { text: params.text, enter: params.enter === true };
}

export function capturedOf(message) {
  if (!isObject(message) || typeof message.id !== "string" || !["text", "image", "files"].includes(message.kind)) return null;
  const count = (value) => (Number.isFinite(value) && value >= 0 ? value : 0);
  return {
    id: message.id,
    kind: message.kind,
    copiedAt: count(message.copiedAt),
    bytes: count(message.bytes),
    files: count(message.files),
    masked: message.masked === true,
    ...(typeof message.source === "string" && message.source !== "" ? { source: message.source } : {}),
  };
}

export function changedOf(message) {
  if (!isObject(message)) return null;
  const at = typeof message.at === "number" && Number.isFinite(message.at) && message.at >= 0 ? message.at : Date.now();
  const count = typeof message.count === "number" && Number.isInteger(message.count) && message.count >= 0 ? message.count : undefined;
  const latestId = typeof message.latestId === "string" && message.latestId !== "" ? message.latestId : message.latestId === null ? null : undefined;
  return {
    at,
    ...(count !== undefined ? { count } : {}),
    ...(latestId !== undefined ? { latestId } : {}),
  };
}

const whole = (value) => (Number.isFinite(value) && value >= 0 ? value : 0);

function serviceText(item) {
  const image = item.kind === "image" && isObject(item.image) ? { width: whole(item.image.width), height: whole(item.image.height), bytes: whole(item.image.bytes) } : null;
  const kind = image ? "image" : item.kind === "files" ? "files" : item.kind === "html" ? "html" : "text";
  const masked = item.masked === true;
  const files = !masked && Array.isArray(item.files) ? item.files.filter((path) => typeof path === "string" && path.length > 0) : null;
  const html = !masked && typeof item.html === "string" && item.html.length > 0 ? item.html : null;
  const note = !masked && typeof item.note === "string" && item.note.length > 0 ? item.note : null;
  const sourceApp = typeof item.sourceApp === "string" && item.sourceApp.length > 0 ? item.sourceApp : null;
  const pinned = typeof item.pinned === "boolean" ? item.pinned : undefined;
  return {
    id: String(item.id),
    text: typeof item.text === "string" ? item.text : "",
    truncated: item.truncated === true,
    copiedAt: typeof item.copiedAt === "number" && Number.isFinite(item.copiedAt) ? item.copiedAt : 0,
    favorite: item.favorite === true,
    masked,
    kind,
    ...(image ? { image } : {}),
    ...(files ? { files } : {}),
    ...(html ? { html } : {}),
    ...(note ? { note } : {}),
    ...(sourceApp ? { sourceApp } : {}),
    ...(pinned !== undefined ? { pinned } : {}),
  };
}

export function serviceImage(answer) {
  if (!isObject(answer) || typeof answer.id !== "string" || typeof answer.data !== "string") throw clipboardError("failed", "clipboard/v1 image got no image back");
  return {
    id: answer.id,
    size: answer.size === "original" ? "original" : "thumb",
    mime: answer.mime === "image/jpeg" ? "image/jpeg" : "image/png",
    width: whole(answer.width),
    height: whole(answer.height),
    bytes: whole(answer.bytes),
    data: answer.data,
  };
}

export function serviceTexts(answer) {
  const items = Array.isArray(answer?.items) ? answer.items : [];
  return { items: items.filter((item) => isObject(item) && typeof item.id === "string").map(serviceText) };
}

export function apply(ctx) {
  let actionsProvider = null;
  const actions = createClipboardActionSeam(ctx, {
    onChange: () => actionsProvider?.emit("changed", {}),
  });

  actionsProvider = ctx.services.provide(clipboardActionsV1, clipboardActionsService(actions));

  const history = async (limit, images = false, includeRich = false) =>
    serviceTexts(
      await ctx.rust
        .call("clipboard.history", {
          limit: limit ?? null,
          ...(images ? { images: true } : {}),
          ...(includeRich ? { includeRich: true } : {}),
        })
        .catch((error) => {
          throw fromRust(error);
        }),
    );
  ctx.inject(["search.sources"], (inner) => {
    inner.searchSources.register(clipboardSearchSource(history, (caller) => requireClipboardGrant(ctx, caller, READ_PERMISSION, "history")));
  });

  const clipboardProvider = ctx.services.provide(clipboardV1, {
    history: async (params, caller) => {
      const limit = limitOf(params);
      const images = imagesOf(params);
      const includeRich = includeRichOf(params);
      await requireClipboardGrant(ctx, caller, READ_PERMISSION, "history");
      if (includeRich) checkRichPermission(ctx, caller);
      return history(limit, images, includeRich);
    },
    image: async (params, caller) => {
      const validated = imageParamsOf(params);
      await requireClipboardGrant(ctx, caller, READ_PERMISSION, "image");
      return serviceImage(
        await ctx.rust.call("clipboard.image", validated).catch((error) => {
          throw fromRust(error);
        }),
      );
    },
    copyText: async (params) => {
      const { text } = copyParamsOf(params);
      await ctx.rust.call("clipboard.copyText", { text }).catch((error) => {
        throw fromRust(error);
      });
      return { ok: true };
    },
    pasteText: async (params, caller) => {
      const { text, enter } = pasteParamsOf(params);
      await requireClipboardGrant(ctx, caller, PASTE_PERMISSION, "pasteText");
      await ctx.rust.call("clipboard.pasteText", { text, enter }).catch((error) => {
        throw fromRust(error);
      });
      return { ok: true };
    },
    copyImage: async (params, caller) => {
      await requireClipboardWriteAccess(ctx, caller, "copyImage");
      const validated = copyImageParamsOf(params);
      return serviceCopiedImage(
        await ctx.rust.call("clipboard.copyImage", validated).catch((error) => {
          throw fromRust(error);
        }),
      );
    },
    setFavorite: async (params, caller) => {
      await requireClipboardWriteAccess(ctx, caller, "setFavorite");
      const { id, favorite } = setFavoriteParamsOf(params);
      await ctx.rust.call("clipboard.setFavorite", { id, favorite }).catch((error) => {
        throw fromRust(error);
      });
      return { ok: true, id, favorite };
    },
    remove: async (params, caller) => {
      await requireClipboardWriteAccess(ctx, caller, "remove");
      const { id } = removeParamsOf(params);
      await ctx.rust.call("clipboard.remove", { id }).catch((error) => {
        throw fromRust(error);
      });
      return { ok: true, id };
    },
  });
  let watchingChanged = false;
  const syncWatch = (enabled) => {
    if (watchingChanged === enabled) return;
    watchingChanged = enabled;
    void ctx.rust.call("clipboard.watch", { enabled }).catch(() => undefined);
  };
  clipboardProvider.onInterest?.((events) => {
    syncWatch(Array.isArray(events) && events.includes("changed"));
  });
  ctx.effect(() => () => syncWatch(false), "clipboard.changed.watch");
  ctx.rust.on("clipboard.captured", (message) => {
    const event = capturedOf(message);
    if (event) clipboardProvider.emit("captured", event);
  });
  ctx.rust.on("clipboard.changed", (message) => {
    const event = changedOf(message);
    if (event) clipboardProvider.emit("changed", event);
  });
}
