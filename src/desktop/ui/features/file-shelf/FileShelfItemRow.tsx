import { Check, Copy, Eye, Pin, PinOff } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { FileShelfItem } from "./api";
import { formatFileSize } from "./fileShelf";
import { FileShelfItemIcon } from "./FileShelfItemIcon";
import { FileShelfItemMenu } from "./FileShelfItemMenu";
import type { FileShelfItemProps } from "./itemProps";
import { useShelfItemPointer } from "./useShelfItemPointer";

function folderOf(item: FileShelfItem) {
  const folder = item.path.slice(0, Math.max(0, item.path.length - item.name.length)).replace(/[\\/]+$/, "");
  return folder || item.path;
}

export function FileShelfItemRow(props: FileShelfItemProps) {
  const { item, isRecent, isSelected, supportsQuickLook, menuOpen, onQuickLook, onTogglePin } = props;
  const text = useTranslation().fileShelf;
  const { isAvailable, copied, copy, hitProps } = useShelfItemPointer(props);
  const status = item.missing ? text.missing : item.unreachable ? text.unreachable : null;
  const className = [
    "island-list-row",
    "shelf-item",
    item.missing ? "shelf-item--missing" : "",
    isSelected ? "island-list-row--selected" : "",
    menuOpen ? "island-list-row--menu" : "",
    isRecent ? "shelf-item--recent" : "",
  ].filter(Boolean).join(" ");

  return (
    <article className={className} role="listitem" aria-selected={isSelected} data-shelf-id={item.id}>
      <button className="island-list-row__hit" type="button" aria-label={item.name} {...hitProps} />
      <FileShelfItemIcon id={item.id} name={item.name} isDir={item.isDir} available={isAvailable} />
      <span className="island-list-row__text">
        <span className="island-list-row__main shelf-item__name">{item.name}</span>
        {copied ? (
          <span className="island-list-row__meta island-list-row__meta--accent" role="status"><span>{text.copied}</span></span>
        ) : (
          <span className="island-list-row__meta">
            <span>{folderOf(item)}</span>
            <span className={status ? "island-list-row__warn" : undefined}>{`· ${status ?? (item.isDir ? text.folder : formatFileSize(item.size))}`}</span>
          </span>
        )}
      </span>
      {item.pinned && (
        <span className="island-list-row__mark" aria-hidden="true"><Pin size={14} strokeWidth={2.2} /></span>
      )}
      <span className="island-list-row__actions">
        <button
          className={`island-list-icon-button${item.pinned ? " island-list-icon-button--on" : ""}`}
          type="button"
          aria-label={item.pinned ? text.unpin : text.pin}
          title={item.pinned ? text.unpin : text.pin}
          aria-pressed={item.pinned}
          onClick={() => onTogglePin(item.id)}
        >
          {item.pinned ? <PinOff size={14} strokeWidth={2.2} /> : <Pin size={14} strokeWidth={2.2} />}
        </button>
        {supportsQuickLook && (
          <button
            className="island-list-icon-button"
            type="button"
            aria-label={text.quickLookHint}
            title={text.quickLookHint}
            onClick={() => onQuickLook(item.id)}
          >
            <Eye size={14} strokeWidth={2.2} />
          </button>
        )}
        {isAvailable && (
          <button className="island-list-icon-button" type="button" aria-label={copied ? text.copied : text.copyItem} title={text.copyItem} onClick={copy}>
            {copied ? <Check size={14} strokeWidth={2.6} /> : <Copy size={14} strokeWidth={2.2} />}
          </button>
        )}
        <FileShelfItemMenu {...props} isAvailable={isAvailable} />
      </span>
    </article>
  );
}
