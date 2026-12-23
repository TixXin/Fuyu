import type { Translations } from "../../../i18n";
import { NO_CHAT_UNREAD } from "../feed/chatUnread.ts";
import { MessageSourceIcon } from "../MessageSourceIcon";
import { mailBadgeCount } from "../messagePreview";
import { messagesIsland } from "./islandState";
import "./UnreadItem.css";

export function UnreadItem({ t }: { t: Translations }) {
  const messages = messagesIsland.use();
  const { total, latest } = messages?.unread ?? NO_CHAT_UNREAD;
  if (!messages || !latest) return null;
  const label = t.messages.unreadCount(total);
  return (
    <button className="island-unread" type="button" aria-label={label} title={label} onClick={() => messages.open(latest)}>
      <span className="island-unread__icon"><MessageSourceIcon source={latest} size={14} /></span>
      <span>{mailBadgeCount(total)}</span>
    </button>
  );
}
