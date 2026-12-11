import type { IslandNotice } from "../../../lib/island-notices/service";
import type { Translations } from "../../../i18n";
import { fileNameOf, MAX_NOTICE_OFFERS, offerTitle, type Offer } from "./fileHandlers.ts";

export const SHELL_NOTICE_OWNER = "fuyu.shell-open";
export const SHELL_NOTICE_MS = 20_000;

type Text = Translations["island"]["shellOpen"];

const base = { pluginId: SHELL_NOTICE_OWNER, pluginName: { "zh-CN": "浮屿", en: "Fuyu" }, layout: "card" as const };

export function pickNotice(offers: readonly Offer[], files: readonly string[], text: Text, locale: string): IslandNotice {
  return {
    ...base,
    title: text.pickTitle(files.length),
    body: text.pickBody(fileNameOf(files[0] ?? ""), files.length),
    durationMs: SHELL_NOTICE_MS,
    actions: offers.slice(0, MAX_NOTICE_OFFERS).map((offer) => ({ id: offer.key, title: offerTitle(offer, locale) })),
  };
}

export function noHandlerNotice(count: number, text: Text): IslandNotice {
  return { ...base, title: text.noHandlerTitle, body: text.noHandlerBody(count), durationMs: 6000, actions: [] };
}

export function unreadableNotice(text: Text): IslandNotice {
  return { ...base, title: text.unreadableTitle, body: text.unreadableBody, durationMs: 6000, actions: [] };
}

export function failedNotice(handler: string, reason: string, text: Text): IslandNotice {
  return { ...base, title: text.failedTitle(handler), body: text.failedBody(reason), durationMs: 8000, actions: [] };
}
