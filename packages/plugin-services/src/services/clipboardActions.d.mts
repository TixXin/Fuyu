import type { ServiceDefinition } from "../define.mjs";

export type ClipboardActionWireItem = {
  id: string;
  kind: "text" | "image" | "files";
  text?: string;
  preview?: string;
  masked?: boolean;
  truncated?: boolean;
  /** Image entries: the PNG file Fuyu keeps for it. */
  path?: string;
  /** Files entries: the copied paths, at most 100. */
  files?: string[];
};

export type ClipboardActionEntry = {
  id: string;
  label: string;
  note: string | null;
  icon: string;
  group: "paste" | "entry" | "record";
  keywords: string[];
  order: number;
};

export type ClipboardActionsMethods = {
  /** Actions plugins registered in the plugin host with `clipboardActions.register` whose `match` accepts this item. */
  actions(params: { item: ClipboardActionWireItem; surface?: "clipboard" | "selection"; locale?: "zh" | "en" }): { actions: ClipboardActionEntry[] };
  run(params: { id: string; item: ClipboardActionWireItem; surface?: "clipboard" | "selection"; locale?: "zh" | "en" }): { text: string | null };
};

export type ClipboardActionsEvents = { changed: {} };

export type ClipboardActionsErrorCode = "bad-params" | "not-found" | "failed";

/** @since 0.3.15-beta.3 */
export const clipboardActionsV1: ServiceDefinition<ClipboardActionsMethods, ClipboardActionsEvents, {}>;
