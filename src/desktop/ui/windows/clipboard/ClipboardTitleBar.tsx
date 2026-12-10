import { Columns2, List, Maximize2, Minimize2, Pin, PinOff, X } from "lucide-react";
import { RowMenu, type RowMenuItem } from "../../components/list/RowMenu";
import { ViewPillContent } from "../../components/list/ViewPill";
import type { ClipboardPopupLayout } from "../../features/clipboard/api";
import { useTranslation } from "../../i18n";

type ClipboardTitleBarProps = {
  pinned: boolean;
  expanded: boolean;
  layout?: ClipboardPopupLayout;
  onLayoutChange?: (layout: ClipboardPopupLayout) => void;
  onTogglePin: () => void;
  onToggleExpanded: () => void;
  onClose: () => void;
};

const POPUP_LAYOUTS: readonly ClipboardPopupLayout[] = ["standard", "wide"];

export function ClipboardTitleBar({ pinned, expanded, layout = "standard", onLayoutChange, onTogglePin, onToggleExpanded, onClose }: ClipboardTitleBarProps) {
  const clipboard = useTranslation().clipboard;
  const text = clipboard.window;
  const viewMenu = clipboard.viewMenu;
  const pinLabel = pinned ? text.unpin : text.pin;
  const expandLabel = expanded ? clipboard.manage.collapse : clipboard.manage.expand;
  const LayoutIcon = layout === "wide" ? Columns2 : List;
  const layoutItems: RowMenuItem[] = POPUP_LAYOUTS.map((mode) => {
    const ItemIcon = mode === "wide" ? Columns2 : List;
    return {
      key: mode,
      label: viewMenu.layout[mode],
      icon: <ItemIcon size={14} strokeWidth={1.8} aria-hidden="true" />,
      selected: layout === mode,
      onSelect: () => onLayoutChange?.(mode),
    };
  });

  return (
    <header className="clipboard-titlebar" data-tauri-drag-region>
      <span className="clipboard-titlebar__title" data-tauri-drag-region>{expanded ? clipboard.manage.label : text.title}</span>
      {!expanded && onLayoutChange && (
        <RowMenu
          label={`${viewMenu.layoutLabel} · ${viewMenu.layout[layout]}`}
          items={layoutItems}
          selection="radio"
          buttonClassName="island-view-pill clipboard-titlebar__layout-pill"
        >
          <ViewPillContent icon={<LayoutIcon size={12} strokeWidth={1.9} aria-hidden="true" />} label={viewMenu.layout[layout]} />
        </RowMenu>
      )}
      <button
        type="button"
        className={`clipboard-titlebar__button${expanded ? " clipboard-titlebar__button--on" : ""}`}
        aria-label={expandLabel}
        aria-pressed={expanded}
        title={expandLabel}
        onClick={onToggleExpanded}
      >
        {expanded ? <Minimize2 size={13} /> : <Maximize2 size={13} />}
      </button>
      <button
        type="button"
        className={`clipboard-titlebar__button${pinned ? " clipboard-titlebar__button--on" : ""}`}
        aria-label={pinLabel}
        aria-pressed={pinned}
        title={pinLabel}
        onClick={onTogglePin}
      >
        {pinned ? <PinOff size={14} /> : <Pin size={14} />}
      </button>
      <button type="button" className="clipboard-titlebar__button" aria-label={text.close} title={text.close} onClick={onClose}>
        <X size={14} />
      </button>
    </header>
  );
}
