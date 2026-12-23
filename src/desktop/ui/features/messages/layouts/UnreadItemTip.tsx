import { MessageCircle, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "../../../i18n";
import { isCollapsedItemHidden, placeCollapsedItem } from "../../../lib/settings/collapsedItems";
import { useCollapsedPlacements } from "../../../lib/settings/useCollapsedPlacements";
import { finishUnreadTip, isUnreadTipDone } from "../feed/storage";
import "./UnreadItemTip.css";

const ITEM = "unread";

export function UnreadItemTip({ received }: { received: boolean }) {
  const text = useTranslation().messages.feed;
  const { placements, save } = useCollapsedPlacements();
  const [done, setDone] = useState(isUnreadTipDone);
  const placed = !isCollapsedItemHidden(placements, ITEM);
  useEffect(() => {
    if (placed && !done) finishUnreadTip();
  }, [placed, done]);
  if (done || placed || !received) return null;
  const close = () => {
    finishUnreadTip();
    setDone(true);
  };
  return (
    <div className="unread-item-tip" role="note">
      <MessageCircle size={14} strokeWidth={1.8} aria-hidden="true" />
      <span className="unread-item-tip__text">{text.unreadTip}</span>
      <button type="button" className="unread-item-tip__add" onClick={() => { save(placeCollapsedItem(placements, ITEM)); close(); }}>{text.unreadTipAdd}</button>
      <button type="button" className="unread-item-tip__close" aria-label={text.unreadTipClose} title={text.unreadTipClose} onClick={close}><X size={13} strokeWidth={2} aria-hidden="true" /></button>
    </div>
  );
}
