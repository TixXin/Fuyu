import type { ServiceDefinition } from "../define.mjs";
import type { ClipboardImage, ClipboardTexts } from "../generated/rust.mjs";

export type { ClipboardImage, ClipboardImageInfo, ClipboardText, ClipboardTexts } from "../generated/rust.mjs";

export type ClipboardMethods = {
  /** Newest entries first: text only, or text and images with `images: true` (`kind: "image"`, empty `text`, size in `image`). Entries Fuyu marked sensitive come with `masked: true` and only their masked preview as `text`. */
  history(params: { limit?: number; images?: boolean }): ClipboardTexts;
  /**
   * One image from the history as base64 in `data`. `size` is `"thumb"` (at most 128 px a side; sent as JPEG when the PNG is over `maxBytes`) or `"original"` (the PNG as copied).
   * `maxBytes` is 1024 to 20 MB, default 20 MB. Fails with `not-found`, `masked` (marked sensitive) or `too-large` (over `maxBytes`).
   * @since 0.3.17-beta.6
   */
  image(params: { id: string; size?: "thumb" | "original"; maxBytes?: number }): ClipboardImage;
  copyText(params: { text: string }): { ok: true };
  pasteText(params: { text: string; enter?: boolean }): { ok: true };
};

/** Sent each time the history records a new entry. Carries no content, not even for plugins that may read the history: call `history` for the text. Entries Fuyu skipped, private ones and ones from sync are not announced. */
export type ClipboardCaptured = {
  id: string;
  kind: "text" | "image" | "files";
  copiedAt: number;
  /** Text length in UTF-8 bytes, or the PNG size for images; 0 for files. */
  bytes: number;
  files: number;
  masked: boolean;
  /** The app it was copied from, when known. */
  source?: string;
};

export type ClipboardEvents = { captured: ClipboardCaptured };

/** @since 0.3.11 */
export const clipboardV1: ServiceDefinition<ClipboardMethods, ClipboardEvents, {}>;
