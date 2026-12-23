import { IM_SOURCE_IDS, imSourceBadge, type ImSourceId, type ImSourceSnapshot } from "../im-sources/imSourcesState.ts";
import type { MessageSource } from "../messagePreview.ts";
import type { QQNotification } from "../qq-notifications/api.ts";
import type { ReminderItem } from "../wechat/api.ts";
import { buildFeed, feedKey, type FeedItem, type FeedText } from "./feedModel.ts";

export type ChatSource = Exclude<MessageSource, "qqMail">;

export type ChatUnread = {
  total: number;
  counts: Partial<Record<ChatSource, number>>;
  latest: ChatSource | null;
};

export type ChatUnreadInput = {
  qq: { enabled: boolean; items: readonly QQNotification[] };
  wechat: { enabled: boolean; items: readonly ReminderItem[]; pending: boolean; lastAttentionAt: number | null };
  im: Readonly<Record<ImSourceId, Pick<ImSourceSnapshot, "enabled" | "items">>> | null;
  handled: ReadonlySet<string>;
};

export const NO_CHAT_UNREAD: ChatUnread = { total: 0, counts: {}, latest: null };

const NO_TEXT: FeedText = { wechat: "", newReminder: "", plainReason: () => "", flashBody: "", noSubject: "" };
const noOtp = () => null;

function imCount({ enabled, items }: Pick<ImSourceSnapshot, "enabled" | "items">, isHandled: (id: string) => boolean): number {
  if (items[0]?.kind === "badge" && isHandled(items[0].id)) return 0;
  const { count, dot } = imSourceBadge({ enabled, items: items.filter((item) => !isHandled(item.id)) });
  return count > 0 ? count : Number(dot);
}

export function chatUnread({ qq, wechat, im, handled }: ChatUnreadInput): ChatUnread {
  const shown: Partial<Record<ImSourceId, ImSourceSnapshot["items"]>> = {};
  const counts: ChatUnread["counts"] = {};
  if (im) {
    for (const id of IM_SOURCE_IDS) {
      const count = imCount(im[id], (item) => handled.has(feedKey(id, item)));
      if (count === 0) continue;
      counts[id] = count;
      shown[id] = im[id].items;
    }
  }
  const unread = buildFeed({
    qq: qq.enabled ? qq.items : null,
    wechat: wechat.enabled ? wechat : null,
    mailboxes: [], im: shown, handled, findOtp: noOtp, now: 0, text: NO_TEXT,
  }).filter((item): item is FeedItem & { source: ChatSource } => item.unread > 0 && item.source !== "qqMail");
  for (const { source } of unread) if (source === "qq" || source === "wechat") counts[source] = (counts[source] ?? 0) + 1;
  const total = Object.values(counts).reduce((sum, count) => sum + count, 0);
  return total === 0 ? NO_CHAT_UNREAD : { total, counts, latest: unread[0]?.source ?? null };
}

export function otherChatUnread(counts: ChatUnread["counts"]): { source: ImSourceId | null; count: number } {
  const pending = IM_SOURCE_IDS.filter((id) => counts[id]);
  return { source: pending[0] ?? null, count: pending.reduce((sum, id) => sum + (counts[id] ?? 0), 0) };
}

export function firstUnreadSource(counts: ChatUnread["counts"]): ChatSource | null {
  return counts.qq ? "qq" : counts.wechat ? "wechat" : otherChatUnread(counts).source;
}
