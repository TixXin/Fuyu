import { useRef } from "react";
import { Copy, ExternalLink, Eye, FileArchive, FolderOpen, Image, Pin, PinOff, Share2, X } from "lucide-react";
import { RowMenu, type RowMenuGroup, type RowMenuItem } from "../../components/list/RowMenu";
import { useTranslation } from "../../i18n";
import { convertibleFormatsFor, formatLabel } from "./convert";
import type { FileShelfItemProps } from "./itemProps";

type MenuProps = Pick<
  FileShelfItemProps,
  "item" | "supportsQuickLook" | "busy" | "onMenuOpenChange" | "onOpenFile" | "onQuickLook" | "onShare" | "onReveal" | "onTogglePin" | "onConvertImage" | "onPackZip" | "onRemove"
> & {
  isAvailable: boolean;
  onCopyItem?: () => void;
};

export function FileShelfItemMenu({
  item,
  isAvailable,
  supportsQuickLook,
  busy,
  onMenuOpenChange,
  onCopyItem,
  onOpenFile,
  onQuickLook,
  onShare,
  onReveal,
  onTogglePin,
  onConvertImage,
  onPackZip,
  onRemove,
}: MenuProps) {
  const t = useTranslation();
  const text = t.fileShelf;
  const triggerRef = useRef<HTMLButtonElement>(null);
  const share = () => {
    const rect = triggerRef.current?.getBoundingClientRect();
    onShare(item.id, rect ? { x: rect.left + rect.width / 2, y: rect.bottom } : undefined);
  };
  const convertFormats = isAvailable ? convertibleFormatsFor(item.name, item.isDir) : [];
  const keepItems: RowMenuItem[] = onCopyItem
    ? [
        {
          key: "pin",
          label: item.pinned ? text.unpin : text.pin,
          icon: item.pinned ? <PinOff size={14} strokeWidth={2} /> : <Pin size={14} strokeWidth={2} />,
          onSelect: () => onTogglePin(item.id),
        },
        { key: "copy", label: text.copyItem, icon: <Copy size={14} strokeWidth={2} />, disabled: !isAvailable, onSelect: onCopyItem },
      ]
    : [];
  const groups: RowMenuGroup[] = [
    {
      key: "open",
      items: [
        ...(supportsQuickLook
          ? [{ key: "quick-look", label: text.quickLook, icon: <Eye size={14} strokeWidth={2} />, onSelect: () => onQuickLook(item.id) }]
          : []),
        { key: "open", label: text.open, icon: <ExternalLink size={14} strokeWidth={2} />, disabled: !isAvailable, onSelect: () => onOpenFile(item.id) },
        { key: "reveal", label: text.reveal, icon: <FolderOpen size={14} strokeWidth={2} />, disabled: !isAvailable, onSelect: () => onReveal(item.id) },
        { key: "share", label: text.share, icon: <Share2 size={14} strokeWidth={2} />, onSelect: share },
      ],
    },
    { key: "keep", items: keepItems },
    {
      key: "tools",
      items: [
        ...convertFormats.map((format) => ({
          key: `convert-${format}`,
          label: text.convertTo(formatLabel(format)),
          icon: <Image size={14} strokeWidth={2} />,
          disabled: busy,
          onSelect: () => onConvertImage(item.id, format),
        })),
        {
          key: "pack-zip",
          label: text.packZipItem,
          icon: <FileArchive size={14} strokeWidth={2} />,
          disabled: !isAvailable || busy,
          onSelect: () => onPackZip(item.id),
        },
      ],
    },
    {
      key: "remove",
      items: [
        { key: "remove", label: text.removeItem, icon: <X size={14} strokeWidth={2.2} />, danger: true, onSelect: () => onRemove(item.id) },
      ],
    },
  ];
  return (
    <RowMenu
      label={t.common.more}
      triggerRef={triggerRef}
      onOpenChange={onMenuOpenChange}
      groups={groups}
    />
  );
}
