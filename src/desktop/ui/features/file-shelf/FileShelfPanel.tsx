import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowDownToLine, Inbox } from "lucide-react";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { canPackZip } from "./convert";
import { quickLookTargetOnSpace } from "./fileShelf";
import { FileShelfHeader, type ShelfView } from "./FileShelfHeader";
import { FileShelfItemRow } from "./FileShelfItemRow";
import { FileShelfItemTile } from "./FileShelfItemTile";
import { EMPTY_SELECTION, filterShelfItems, keepVisible, selectEntry, targetIds } from "./selection";
import { loadShelfLayout, saveShelfLayout, type ShelfLayout } from "./storage";
import type { FileShelfController } from "./useFileShelf";
import "../../components/list/IslandList.css";
import "../../components/list/IslandListOnyx.css";
import "./FileShelfPanel.css";
import "./FileShelfOnyx.css";

const LEFT_OUT_SHOWN = 3;

function isEditableElement(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  return target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT";
}

export function FileShelfPanel({
  shelf,
  isDropTarget,
  revealOnDoubleClick,
  supportsQuickLook = isMacOS,
}: {
  shelf: FileShelfController;
  isDropTarget: boolean;
  revealOnDoubleClick: boolean;
  supportsQuickLook?: boolean;
}) {
  const t = useTranslation();
  const [query, setQuery] = useState("");
  const [view, setView] = useState<ShelfView>("all");
  const [layout, setLayout] = useState<ShelfLayout>(loadShelfLayout);
  const [menuItemId, setMenuItemId] = useState<string | null>(null);
  const [rawSelection, setSelection] = useState(EMPTY_SELECTION);
  const panelRef = useRef<HTMLElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const { items, error, notice, leftOut, recentDrop, refresh } = shelf;
  const recentIds = new Set(recentDrop?.ids ?? []);
  const visible = useMemo(
    () => filterShelfItems(view === "pinned" ? items.filter((item) => item.pinned) : items, query),
    [items, query, view],
  );
  const visibleIds = useMemo(() => visible.map((item) => item.id), [visible]);
  const selection = keepVisible(rawSelection, visibleIds);
  const selected = new Set(selection.ids);
  const Item = layout === "grid" ? FileShelfItemTile : FileShelfItemRow;
  const canZipSelected = canPackZip(visible.filter((item) => selected.has(item.id)));

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!recentDrop) return;
    setQuery("");
    setView("all");
    listRef.current?.scrollTo({ top: 0, behavior: "smooth" });
  }, [recentDrop]);

  useEffect(() => {
    if (!supportsQuickLook) return;
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target;
      const inPanel = target instanceof Node && panelRef.current?.contains(target);
      const onDocument = target === document.body || target === document.documentElement;
      if (!inPanel && !onDocument) return;
      const itemId = quickLookTargetOnSpace({
        supportsQuickLook,
        key: event.key,
        code: event.code,
        altKey: event.altKey,
        ctrlKey: event.ctrlKey,
        metaKey: event.metaKey,
        shiftKey: event.shiftKey,
        menuOpen: menuItemId !== null,
        editableTarget: isEditableElement(target),
        selectedIds: selection.ids,
        anchorId: selection.anchor,
      });
      if (!itemId) return;
      event.preventDefault();
      event.stopPropagation();
      void shelf.quickLook(itemId);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [menuItemId, selection.anchor, selection.ids, shelf, supportsQuickLook]);

  return (
    <section ref={panelRef} className={`island-list-page shelf-page${isDropTarget ? " shelf-page--dropping" : ""}`} aria-label={t.fileShelf.title}>
      <FileShelfHeader
        view={view}
        layout={layout}
        count={items.length}
        noticeKey={recentDrop?.allExisting ? recentDrop.key : null}
        query={query}
        selectedCount={selection.ids.length}
        busy={shelf.busy}
        canZipSelected={canZipSelected}
        onViewChange={setView}
        onLayoutChange={(next) => {
          setLayout(next);
          saveShelfLayout(next);
        }}
        onQueryChange={setQuery}
        onClear={() => void shelf.clear()}
        onCopySelected={() => void shelf.copy(selection.ids)}
        onPackZipSelected={() => void shelf.packZip(selection.ids).then((ok) => { if (ok) setSelection(EMPTY_SELECTION); })}
        onShareSelected={(anchor) => void shelf.share(selection.ids, anchor)}
        onRemoveSelected={() => void shelf.remove(selection.ids)}
        onClearSelection={() => setSelection(EMPTY_SELECTION)}
      />
      {error && <p className="shelf-page__error" role="alert">{error}</p>}
      {notice && (
        <p className="shelf-page__notice" role="status">
          {notice === "unreachable" ? t.fileShelf.noticeUnreachable : t.fileShelf.noticeMissing}
        </p>
      )}
      {leftOut.length > 0 && (
        <p className="shelf-page__notice" role="status" title={leftOut.join("\n")}>
          {t.fileShelf.zipLeftOut(leftOut.slice(0, LEFT_OUT_SHOWN), leftOut.length)}
        </p>
      )}
      {items.length === 0 ? (
        <div className="island-list-empty">
          <span className="island-list-empty__icon" aria-hidden="true">
            {isDropTarget ? <ArrowDownToLine size={22} strokeWidth={1.9} /> : <Inbox size={22} strokeWidth={1.8} />}
          </span>
          <strong>{isDropTarget ? t.fileShelf.dropHint : t.fileShelf.empty}</strong>
          {!isDropTarget && <small>{t.fileShelf.emptyHint}</small>}
        </div>
      ) : visible.length === 0 ? (
        <div className="island-list-empty"><small>{t.fileShelf.emptySearch}</small></div>
      ) : (
        <div
          ref={listRef}
          className={`island-list shelf-list${layout === "grid" ? " shelf-grid" : ""}`}
          role="list"
          aria-multiselectable="true"
          onClick={(event) => {
            if (event.target === event.currentTarget && selection.ids.length > 0) {
              event.stopPropagation();
              setSelection(EMPTY_SELECTION);
            }
          }}
        >
          {visible.map((item) => (
            <Item
              key={item.id}
              item={item}
              isRecent={recentIds.has(item.id)}
              isSelected={selected.has(item.id)}
              supportsQuickLook={supportsQuickLook}
              menuOpen={menuItemId === item.id}
              busy={shelf.busy}
              onMenuOpenChange={(open) => setMenuItemId((current) => (open ? item.id : current === item.id ? null : current))}
              onSelect={(id, mode) => setSelection((current) => selectEntry(keepVisible(current, visibleIds), visibleIds, id, mode))}
              onDragOut={(id) => void shelf.startDrag(targetIds(selection, id))}
              onOpen={(id) => void (revealOnDoubleClick ? shelf.reveal(id) : shelf.open(id))}
              onOpenFile={(id) => void shelf.open(id)}
              onQuickLook={(id) => void shelf.quickLook(id)}
              onShare={(id, anchor) => void shelf.share(targetIds(selection, id), anchor)}
              onCopy={(id) => shelf.copy([id])}
              onReveal={(id) => void shelf.reveal(id)}
              onTogglePin={(id) => void shelf.togglePin(id)}
              onConvertImage={(id, format) => void shelf.convertImage(id, format)}
              onPackZip={(id) => void shelf.packZip([id])}
              onRemove={(id) => void shelf.remove([id])}
            />
          ))}
        </div>
      )}
      {isDropTarget && items.length > 0 && (
        <div className="shelf-drop-overlay" aria-hidden="true">
          <ArrowDownToLine size={22} strokeWidth={2.2} />
          <span>{t.fileShelf.dropHint}</span>
        </div>
      )}
    </section>
  );
}
