import type { ServiceDefinition } from "../define.mjs";
import type { ClipboardCopiedImage, ClipboardFavoriteResult, ClipboardImage, ClipboardRemoved, ClipboardTexts } from "../generated/rust.mjs";

export type {
  ClipboardCopiedImage,
  ClipboardFavoriteResult,
  ClipboardImage,
  ClipboardImageInfo,
  ClipboardRemoved,
  ClipboardText,
  ClipboardTexts,
} from "../generated/rust.mjs";

export type ClipboardMethods = {
  /** Newest entries first: text only, or text and images with `images: true` (`kind: "image"`, empty `text`, size in `image`). With `includeRich: true` (requires `"clipboard:rich"` in `fuyu.permissions`, refused for restricted plugins), also includes file entries (`kind: "files"`, `files`) and optional metadata (`html`, `note`, `sourceApp`, `pinned`). Entries Fuyu marked sensitive come with `masked: true`, only their masked preview as `text`, and never expose raw `html`, `files` or `note`. */
  history(params: { limit?: number; images?: boolean; includeRich?: boolean }): ClipboardTexts;
  /**
   * One image from the history as base64 in `data`. `size` is `"thumb"` (at most 128 px a side; sent as JPEG when the PNG is over `maxBytes`) or `"original"` (the PNG as copied).
   * `maxBytes` is 1024 to 20 MB, default 20 MB. Fails with `not-found`, `masked` (marked sensitive) or `too-large` (over `maxBytes`).
   * @since 0.3.17-beta.6
   */
  image(params: { id: string; size?: "thumb" | "original"; maxBytes?: number }): ClipboardImage;
  copyText(params: { text: string }): { ok: true };
  pasteText(params: { text: string; enter?: boolean }): { ok: true };
  /**
   * Copy a PNG or JPEG image (standard base64 in `data`, up to 20 MB) to the system clipboard and record it in clipboard history.
   * Images whose longest side exceeds 4096 px are scaled down proportionally on the computer; the returned `width` and `height` reflect the stored image.
   * Only available to authorized plugin hosts (built-in plugins, `@fuyu/mobile-bridge` from market/dev/builtin, or plugins that declare `"computer:control"` and have been granted computer control). Refused for restricted plugins and windows.
   * @since 0.3.18-beta.1
   */
  copyImage(params: { data: string; mime: "image/png" | "image/jpeg"; width?: number; height?: number }): ClipboardCopiedImage;
  /**
   * Set or clear the favorite flag on a clipboard history entry. Idempotent when the entry already matches `favorite`.
   * Fails with `not-found` or `masked` (marked sensitive). Same caller gate as `copyImage`.
   * @since 0.3.18-beta.1
   */
  setFavorite(params: { id: string; favorite: boolean }): ClipboardFavoriteResult;
  /**
   * Remove one entry from clipboard history.
   * Fails with `not-found` or `masked` (marked sensitive). Same caller gate as `copyImage`.
   * @since 0.3.18-beta.1
   */
  remove(params: { id: string }): ClipboardRemoved;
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

/** Sent when the clipboard history changes (new capture, pin, edit, delete, clear). Carries metadata only; call `history` for entry contents. @since 0.3.18-beta.1 */
export type ClipboardChanged = {
  at: number;
  count?: number;
  latestId?: string | null;
};

export type ClipboardEvents = {
  captured: ClipboardCaptured;
  changed: ClipboardChanged;
};

/** @since 0.3.11 */
export const clipboardV1: ServiceDefinition<ClipboardMethods, ClipboardEvents, {}>;
