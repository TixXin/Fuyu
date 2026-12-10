import { useState, type DragEvent, type MouseEvent } from "react";
import { X } from "lucide-react";
import type { SearchSourceInfo } from "@fuyu/plugin-services";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { SearchIcon } from "./SearchIcon";
import { pinShortcutLabel, pinShortcutRangeLabel, type PinnedSearchItem } from "./pins.ts";

type SearchPinnedShelfProps = {
  pins: readonly PinnedSearchItem[];
  sources: readonly SearchSourceInfo[];
  onRun: (item: PinnedSearchItem) => void;
  onUnpin: (item: PinnedSearchItem) => void;
  onMove: (fromIndex: number, toIndex: number) => void;
  onContextMenu: (event: MouseEvent, item: PinnedSearchItem, index: number) => void;
};

export function SearchPinnedShelf({ pins, sources, onRun, onUnpin, onMove, onContextMenu }: SearchPinnedShelfProps) {
  const t = useTranslation().search;
  const [dragging, setDragging] = useState<number | null>(null);
  const [dropTarget, setDropTarget] = useState<number | null>(null);

  if (pins.length === 0) return null;

  const fallbackIcon = (sourceId: string) => sources.find((source) => source.id === sourceId)?.icon;

  const readDragIndex = (event: DragEvent): number | null => {
    if (dragging !== null) return dragging;
    const raw = event.dataTransfer?.getData("text/plain") ?? "";
    if (!/^\d+$/.test(raw)) return null;
    const parsed = Number(raw);
    return parsed >= 0 && parsed < pins.length ? parsed : null;
  };

  return (
    <section className="search-pinned" aria-label={t.pinned}>
      <div className="search-pinned__header">
        <span className="search-panel__heading search-pinned__heading">{t.pinned}</span>
        <span className="search-pinned__hint">{t.pinnedHint(pinShortcutRangeLabel(isMacOS))}</span>
      </div>
      <ul className="search-pinned__list" role="list">
        {pins.map((item, index) => {
          const shortcut = pinShortcutLabel(index + 1, isMacOS);
          const isOver = dropTarget === index && dragging !== null && dragging !== index;
          const isDragging = dragging === index;
          return (
            <li
              key={`${item.source}\u0000${item.id}`}
              className={`search-pinned__item${isDragging ? " search-pinned__item--dragging" : ""}${isOver ? " search-pinned__item--over" : ""}`}
              draggable
              onDragStart={(event) => {
                setDragging(index);
                event.dataTransfer?.setData("text/plain", String(index));
                if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
              }}
              onDragOver={(event) => {
                event.preventDefault();
                if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
                if (dropTarget !== index) setDropTarget(index);
              }}
              onDragLeave={() => {
                if (dropTarget === index) setDropTarget(null);
              }}
              onDrop={(event) => {
                event.preventDefault();
                const from = readDragIndex(event);
                setDragging(null);
                setDropTarget(null);
                if (from !== null && from !== index) onMove(from, index);
              }}
              onDragEnd={() => {
                setDragging(null);
                setDropTarget(null);
              }}
              onContextMenu={(event) => onContextMenu(event, item, index)}
            >
              <button
                className="search-pinned__button"
                type="button"
                title={item.subtitle ? `${item.title} · ${item.subtitle} (${shortcut})` : `${item.title} (${shortcut})`}
                aria-label={`${item.title} (${shortcut})`}
                onClick={() => onRun(item)}
              >
                <span className="search-pinned__slot" aria-hidden="true">{index + 1}</span>
                <SearchIcon icon={item.icon} fallback={fallbackIcon(item.source)} />
                <span className="search-pinned__title">{item.title}</span>
              </button>
              <button
                className="search-pinned__unpin"
                type="button"
                aria-label={`${t.unpin} ${item.title}`}
                onMouseDown={(event) => event.preventDefault()}
                onClick={(event) => {
                  event.stopPropagation();
                  onUnpin(item);
                }}
              >
                <X size={11} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
