import { Pin } from "lucide-react";
import { useTranslation } from "../../i18n";
import { formatFileSize } from "./fileShelf";
import { FileShelfItemIcon } from "./FileShelfItemIcon";
import { FileShelfItemMenu } from "./FileShelfItemMenu";
import type { FileShelfItemProps } from "./itemProps";
import { useShelfItemPointer } from "./useShelfItemPointer";
import "./FileShelfItemTile.css";

export function FileShelfItemTile(props: FileShelfItemProps) {
  const { item, isRecent, isSelected, menuOpen } = props;
  const text = useTranslation().fileShelf;
  const { isAvailable, copied, copy, hitProps } = useShelfItemPointer(props);
  const status = item.missing ? text.missing : item.unreachable ? text.unreachable : null;
  const meta = copied ? text.copied : status ?? (item.isDir ? text.folder : formatFileSize(item.size));
  const className = [
    "shelf-tile",
    item.missing ? "shelf-tile--missing" : "",
    isSelected ? "shelf-tile--selected" : "",
    menuOpen ? "shelf-tile--menu" : "",
    isRecent ? "shelf-item--recent" : "",
  ].filter(Boolean).join(" ");
  const metaClass = ["shelf-tile__meta", copied ? "shelf-tile__meta--accent" : status ? "shelf-tile__meta--warn" : ""].filter(Boolean).join(" ");

  return (
    <article className={className} role="listitem" aria-selected={isSelected} data-shelf-id={item.id}>
      <button className="shelf-tile__hit" type="button" aria-label={item.name} title={item.name} {...hitProps} />
      <FileShelfItemIcon id={item.id} name={item.name} isDir={item.isDir} available={isAvailable} variant="tile" />
      {item.pinned && (
        <span className="shelf-tile__pin" aria-hidden="true"><Pin size={11} strokeWidth={2.4} /></span>
      )}
      <span className="shelf-tile__name shelf-item__name">{item.name}</span>
      <span className={metaClass} role={copied ? "status" : undefined}>{meta}</span>
      <span className="shelf-tile__menu">
        <FileShelfItemMenu {...props} isAvailable={isAvailable} onCopyItem={copy} />
      </span>
    </article>
  );
}
