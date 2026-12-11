import type { FileShelfItem, ShareAnchor } from "./api";
import type { ImageTargetFormat } from "./convert";
import type { SelectMode } from "./selection";

export type FileShelfItemProps = {
  item: FileShelfItem;
  isRecent: boolean;
  isSelected: boolean;
  supportsQuickLook: boolean;
  menuOpen: boolean;
  busy: boolean;
  onMenuOpenChange: (open: boolean) => void;
  onSelect: (id: string, mode: SelectMode) => void;
  onDragOut: (id: string) => void;
  onOpen: (id: string) => void;
  onOpenFile: (id: string) => void;
  onQuickLook: (id: string) => void;
  onShare: (id: string, anchor?: ShareAnchor) => void;
  onCopy: (id: string) => Promise<boolean>;
  onReveal: (id: string) => void;
  onTogglePin: (id: string) => void;
  onConvertImage: (id: string, format: ImageTargetFormat) => void;
  onPackZip: (id: string) => void;
  onRemove: (id: string) => void;
};
