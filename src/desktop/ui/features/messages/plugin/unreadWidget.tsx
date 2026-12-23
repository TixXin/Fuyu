import { MessageCircle } from "lucide-react";
import { clickOnly } from "../../../components/island-widget/clickOnly";
import { WidgetFrame } from "../../../components/island-widget/WidgetFrame";
import { useTranslation } from "../../../i18n";
import { NO_CHAT_UNREAD } from "../feed/chatUnread.ts";
import { messagesIsland } from "./islandState";
import { unreadRows, type UnreadRow } from "./unreadRows.ts";
import "./unreadWidget.css";

export function UnreadWidget() {
  const t = useTranslation().islandWidgets;
  const messages = messagesIsland.use();
  const mail = messages && messages.enabledSources?.qqMail !== false ? messages.mail.unreadTotal : 0;
  const { rows, total } = unreadRows((messages?.unread ?? NO_CHAT_UNREAD).counts, mail);
  const label = (row: UnreadRow) => `${t.content.sources[row.key]} ${row.count}`;
  const summary = rows.length ? [t.content.unreadSummary(total), ...rows.map(label)].join(", ") : t.content.noUnread;
  const open = () => messages?.open(rows[0]?.source ?? messages.source);
  return (
    <WidgetFrame icon={MessageCircle} title={t.widgets.unread} className="unread-widget">
      <button className="unread-widget__open" type="button" aria-label={`${t.widgets.unread}: ${summary}`} title={summary} onClick={clickOnly(open)}>
        {rows.length ? (
          <>
            <span className="island-widget__big unread-widget__total">{total > 999 ? "999+" : total}</span>
            <span className="unread-widget__rows">
              {rows.map((row) => (
                <span key={row.key} className="unread-widget__row" data-source={row.key} title={label(row)}>
                  <i aria-hidden="true" />
                  {row.count}
                </span>
              ))}
            </span>
          </>
        ) : (
          <span className="island-widget__empty">{t.content.noUnread}</span>
        )}
      </button>
    </WidgetFrame>
  );
}
