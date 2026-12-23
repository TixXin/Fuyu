import { Mail, MessageCircle } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { defineSlot } from "../../plugin-kernel/slots";
import { firstUnreadSource, NO_CHAT_UNREAD } from "../feed/chatUnread.ts";
import { isImSource } from "../im-sources/imSourcesState";
import { messagesIsland } from "./islandState";
import { OWNER } from "./owner.ts";

type SideContext = {
  onOpenPage: (page: "qq") => void;
};

const sideSlot = defineSlot<SideContext>("island.side/v1");

function UnreadRow({ onOpenPage }: SideContext) {
  const t = useTranslation();
  const messages = messagesIsland.use();
  const { total, counts } = messages?.unread ?? NO_CHAT_UNREAD;
  const first = firstUnreadSource(counts);
  return (
    <button
      type="button"
      className="island-side-cell"
      aria-label={t.messages.unreadCount(total)}
      onClick={(event) => {
        event.stopPropagation();
        if (messages && first && isImSource(first)) {
          messages.open(first);
          return;
        }
        onOpenPage("qq");
      }}
    >
      <MessageCircle size={16} strokeWidth={1.6} aria-hidden="true" />
      <span className="island-side-cell__num">{total}</span>
    </button>
  );
}

function MailRow() {
  const t = useTranslation();
  const messages = messagesIsland.use();
  return (
    <button
      type="button"
      className="island-side-cell"
      aria-label={t.messages.newMailLabel}
      onClick={(event) => {
        event.stopPropagation();
        messages?.open("qqMail");
      }}
    >
      <Mail size={16} strokeWidth={1.6} aria-hidden="true" />
      <span className="island-side-cell__dot" aria-hidden="true" />
    </button>
  );
}

sideSlot.add({ id: "unread", order: 20, component: UnreadRow }, OWNER);
sideSlot.add({ id: "mail", order: 30, component: MailRow }, OWNER);
