import { clipboardV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { isNativeError } from "../../../i18n/nativeError";
import { copyMessageText } from "../../../lib/api";
import { addClipboardHistoryText, getClipboardImage, getClipboardTexts, listenClipboardHistoryChanged, pasteClipboardText } from "../api";
import {
  copyParamsOf,
  fromRust,
  imageParamsOf,
  imagesOf,
  includeRichOf,
  limitOf,
  pasteParamsOf,
  serviceImage,
  serviceTexts,
  windowWriteForbidden,
} from "../host/index.mjs";
import { OWNER } from "./owner.ts";

function failed(error: unknown): never {
  if (!isNativeError(error)) throw fromRust({ code: undefined, message: error instanceof Error ? error.message : String(error) });
  throw fromRust({ code: error.code, message: error.message, data: { args: error.args, detail: error.detail } });
}

function imageFailed(error: unknown): never {
  const message = isNativeError(error) || error instanceof Error ? error.message : String(error);
  const code = /\((not-found|masked|too-large|bad-params|inactive)\)$/.exec(message)?.[1];
  throw fromRust({ code, message: code ? message.slice(0, -code.length - 3) : message });
}

const provider = windowServices.provide(clipboardV1, {
  history: async (params) => serviceTexts(await getClipboardTexts(limitOf(params), imagesOf(params), includeRichOf(params)).catch(failed)),
  image: async (params) => serviceImage(await getClipboardImage(imageParamsOf(params)).catch(imageFailed)),
  copyText: async (params) => {
    const { text } = copyParamsOf(params);
    await copyMessageText(text).catch(failed);
    await addClipboardHistoryText(text).catch(() => undefined);
    return { ok: true as const };
  },
  pasteText: async (params) => {
    const { text, enter } = pasteParamsOf(params);
    await pasteClipboardText(text, enter).catch(failed);
    return { ok: true as const };
  },
  copyImage: async () => {
    throw windowWriteForbidden("copyImage");
  },
  setFavorite: async () => {
    throw windowWriteForbidden("setFavorite");
  },
  remove: async () => {
    throw windowWriteForbidden("remove");
  },
}, { owner: OWNER });

void listenClipboardHistoryChanged(() => {
  provider.emit("changed", { at: Date.now() });
}).catch(() => undefined);
