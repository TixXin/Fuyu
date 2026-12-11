import type { ServiceDefinition } from "../define.mjs";
import type { ClipboardTexts } from "../generated/rust.mjs";

export type { ClipboardText, ClipboardTexts } from "../generated/rust.mjs";

export type ClipboardMethods = {
  /** Newest text entries first. Entries Fuyu marked sensitive come with `masked: true` and only their masked preview as `text`. */
  history(params: { limit?: number }): ClipboardTexts;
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
