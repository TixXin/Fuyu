import { otherChatUnread, type ChatUnread } from "../feed/chatUnread.ts";
import type { MessageSource } from "../messagePreview";

export type UnreadRow = { source: MessageSource; key: "qq" | "wechat" | "mail" | "other"; count: number };

export function unreadRows(counts: ChatUnread["counts"], mail: number): { rows: UnreadRow[]; total: number } {
  const rows: UnreadRow[] = [];
  const other = otherChatUnread(counts);
  if (counts.qq) rows.push({ source: "qq", key: "qq", count: counts.qq });
  if (counts.wechat) rows.push({ source: "wechat", key: "wechat", count: counts.wechat });
  if (mail > 0) rows.push({ source: "qqMail", key: "mail", count: mail });
  if (other.source) rows.push({ source: other.source, key: "other", count: other.count });
  return { rows, total: rows.reduce((sum, row) => sum + row.count, 0) };
}
