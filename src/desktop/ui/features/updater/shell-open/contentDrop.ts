import type { CommandItem, TextActionInfo } from "@fuyu/plugin-services";
import type { DroppedHtmlPayload } from "../../plugin-kernel/islandDropGateway.ts";
import { localizedTitle } from "../../plugin-kernel/slotTitle.ts";
import { MAX_NOTICE_OFFERS } from "./fileHandlers.ts";

export type DropCommandArgs = Record<string, string | string[] | boolean | number | null>;

export type ContentDropAction =
  | { id: string; title: string; kind: "plugin-command"; pluginId: string; commandId: string; args: DropCommandArgs }
  | { id: string; title: string; kind: "text-action"; actionId: string; text: string }
  | { id: string; title: string; kind: "open-text-actions"; text: string }
  | { id: string; title: string; kind: "open-ask"; text: string };

export type ContentDropCopy = {
  dropOpenTextActions: string;
  dropOpenAsk: string;
};

const TEXT_ACCEPTS = new Set(["text", "text/plain", "text/markdown", "*"]);
const URL_ACCEPTS = new Set(["url", "text/uri-list", "text", "text/plain", "*"]);
const IMAGE_ACCEPTS = new Set(["image", "image/*", "*"]);

function acceptsOf(item: CommandItem): string[] {
  const candidate = (item as CommandItem & { accepts?: unknown }).accepts;
  if (!Array.isArray(candidate)) return [];
  return candidate.filter((entry): entry is string => typeof entry === "string").map((entry) => entry.toLowerCase());
}

function commandAcceptsPayload(item: CommandItem, payload: DroppedHtmlPayload): boolean {
  if (!item.active) return false;
  const accepts = acceptsOf(item);
  if (accepts.length === 0) return false;
  if (payload.kind === "text") return accepts.some((value) => TEXT_ACCEPTS.has(value));
  if (payload.kind === "url") return accepts.some((value) => URL_ACCEPTS.has(value));
  return accepts.some((value) => IMAGE_ACCEPTS.has(value));
}

export function payloadTextOf(payload: DroppedHtmlPayload): string {
  if (payload.kind === "text") return payload.text;
  if (payload.kind === "url") return payload.url;
  return payload.url ?? "";
}

export function payloadPreviewOf(payload: DroppedHtmlPayload): string {
  const raw = payload.kind === "text"
    ? payload.text
    : payload.kind === "url"
      ? (payload.title ? `${payload.title} · ${payload.url}` : payload.url)
      : (payload.url ? `${payload.name} · ${payload.url}` : payload.name);
  const singleLine = raw.replace(/\s+/g, " ").trim();
  return singleLine.length > 96 ? `${singleLine.slice(0, 95)}…` : singleLine;
}

export function payloadCommandArgs(payload: DroppedHtmlPayload): DropCommandArgs {
  if (payload.kind === "text") {
    return { source: "drop", kind: "text", text: payload.text };
  }
  if (payload.kind === "url") {
    return { source: "drop", kind: "url", url: payload.url, text: payload.url, ...(payload.title ? { title: payload.title } : {}) };
  }
  return {
    source: "drop",
    kind: "image",
    name: payload.name,
    mime: payload.mime,
    ...(payload.url ? { url: payload.url } : {}),
  };
}

export function buildContentDropActions(
  payload: DroppedHtmlPayload,
  options: {
    commands: readonly CommandItem[];
    pluginTextActions: readonly TextActionInfo[];
    copy: ContentDropCopy;
    locale: string;
  },
): ContentDropAction[] {
  const actions: ContentDropAction[] = [];
  const text = payloadTextOf(payload);

  for (const item of options.commands) {
    if (!commandAcceptsPayload(item, payload)) continue;
    const title = localizedTitle(item.title, options.locale) ?? item.id;
    actions.push({
      id: `content:cmd:${item.pluginId}:${item.id}`,
      title,
      kind: "plugin-command",
      pluginId: item.pluginId,
      commandId: item.id,
      args: payloadCommandArgs(payload),
    });
  }

  if (text && (payload.kind === "text" || payload.kind === "url")) {
    for (const action of options.pluginTextActions) {
      actions.push({
        id: `content:text-action:${action.id}`,
        title: action.label,
        kind: "text-action",
        actionId: action.id,
        text,
      });
    }
  }

  if (text) {
    actions.push({
      id: "content:open-text-actions",
      title: options.copy.dropOpenTextActions,
      kind: "open-text-actions",
      text,
    });
    actions.push({
      id: "content:open-ask",
      title: options.copy.dropOpenAsk,
      kind: "open-ask",
      text,
    });
  }

  return actions.slice(0, MAX_NOTICE_OFFERS);
}
