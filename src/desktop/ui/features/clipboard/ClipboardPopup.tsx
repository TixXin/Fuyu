import { useEffect, useMemo, useRef, useState } from "react";
import { Search } from "lucide-react";
import { useLocale, useTranslation } from "../../i18n";
import { sendClipboardPreviewCommand, type ClipboardAiPrompt, type ClipboardCaptureStatus, type ClipboardCopyAs, type ClipboardHistoryItem, type ClipboardPeek, type ClipboardSequenceStep, type ClipboardSnippet, type ClipboardStorageNotice } from "./api";
import { ClipboardActionPanel, type PanelPage } from "./ClipboardActionPanel";
import { ClipboardEditor } from "./ClipboardEditor";
import { ClipboardPopupFooter, ClipboardStatusBars, pausedNow } from "./ClipboardPopupFooter";
import { ClipboardQueuePanel } from "./ClipboardQueuePanel";
import { ClipboardPopupPreview } from "./ClipboardPopupPreview";
import { ClipboardPopupList } from "./ClipboardPopupList";
import { dayGroupStarts } from "./dayGroup";
import { deletedLabel, withoutPending } from "./pendingItems";
import { withListActions } from "./listActions";
import { missingItems, recentItems, type RecentRange } from "./recentRange";
import { popupActions, withPluginClipboardActions } from "./popupActions";
import { popupFilterLabel } from "./popupFilterLabel";
import { filterPopupItems, nextPopupFilter, popupFilters, popupTags, type PopupFilter } from "./popupFilters";
import { isImeKey, popupIndexAfterKey } from "./popupKeys";
import { isPinyinLoaded, loadPinyin, parsePopupQuery, queryNeedsPinyin } from "./popupQuery";
import { isPrimaryKey } from "../../lib/shortcut/shortcut";
import { usePasteQueue } from "./usePasteQueue";
import { usePopupHandlers } from "./usePopupHandlers";
import { usePopupPluginActions } from "./usePopupPluginActions";
import { usePopupPins } from "./usePopupPins";
import { useSpacePeek } from "./useSpacePeek";
import { useStrayKeys, type PopupKeyEvent } from "./useStrayKeys";
import "./ClipboardPopup.css";
import "./ClipboardPopupPanels.css";

const CLOCK_MS = 30_000;

type Mode = "list" | "panel" | "look" | "edit";

export function ClipboardPopup({ items, snippets, openCount, wide, ownsWindow = false, capture, storageNotice, linkPreview = false, pinFavorites = false, aiPrompts, onPaste, onPasteSnippet, onPasteSequence, onClose, onToggleFavorite, onPeek }: {
  items: readonly ClipboardHistoryItem[];
  snippets: readonly ClipboardSnippet[];
  openCount: number;
  wide: boolean;
  ownsWindow?: boolean;
  capture?: ClipboardCaptureStatus;
  storageNotice?: ClipboardStorageNotice;
  linkPreview?: boolean;
  pinFavorites?: boolean;
  aiPrompts?: readonly ClipboardAiPrompt[];
  onPaste: (id: string, plain: boolean, options?: { enter?: boolean; copyAs?: ClipboardCopyAs }) => void;
  onPasteSnippet: (id: string) => void;
  onPasteSequence: (steps: ClipboardSequenceStep[]) => void;
  onClose: () => void;
  onToggleFavorite: (id: string) => void;
  onPeek?: (peek: ClipboardPeek | null) => void;
}) {
  const t = useTranslation();
  const locale = useLocale().locale === "en" ? "en" : "zh";
  const text = t.clipboard.popup;
  const [filter, setFilter] = useState<PopupFilter>("all");
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(-1);
  const [mode, setMode] = useState<Mode>("list");
  const [panelPage, setPanelPage] = useState<PanelPage>("actions");
  const [now, setNow] = useState(() => Date.now());
  const [pinyinReady, setPinyinReady] = useState(() => isPinyinLoaded());
  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLUListElement | null>(null);
  const scrollRef = useRef<((index: number) => void) | null>(null);
  const rootRef = useRef<HTMLElement | null>(null);
  const pointerPickRef = useRef(false);
  const translateInPreview = onPeek ? () => { setMode("look"); window.setTimeout(() => void sendClipboardPreviewCommand({ type: "translate" }).catch(() => {}), 80); } : undefined;
  const { handlers, notice, deletion, edits, saveNote, saveAsNew, pasteText, setPinKey } = usePopupHandlers({ onPaste, onToggleFavorite, onEdit: () => setMode("edit"), onTranslateImage: translateInPreview });
  const { flush } = deletion;
  const queue = usePasteQueue(items, { pasteText, onStart: onPasteSequence });
  const { reset: resetQueue } = queue;

  useEffect(() => {
    flush();
    setFilter("all");
    setQuery("");
    setSelected(-1);
    resetQueue();
    setMode("list");
    setNow(Date.now());
    inputRef.current?.focus();
  }, [openCount, flush, resetQueue]);

  useEffect(() => {
    let timer: number | undefined;
    const sync = () => {
      window.clearInterval(timer);
      timer = document.visibilityState === "hidden" ? undefined : window.setInterval(() => setNow(Date.now()), CLOCK_MS);
    };
    sync();
    document.addEventListener("visibilitychange", sync);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", sync);
    };
  }, []);

  const pending = deletion.pending;
  const visible = useMemo(() => withoutPending(items, pending), [items, pending]);
  const tags = useMemo(() => popupTags(visible), [visible]);
  const filters = popupFilters(tags);
  const onSnippets = filter === "snippets";
  const parsed = useMemo(() => parsePopupQuery(query), [query]);
  const needsPinyin = !onSnippets && queryNeedsPinyin(parsed);
  useEffect(() => {
    if (!needsPinyin || pinyinReady) return;
    let cancelled = false;
    void loadPinyin().then((pinyin) => { if (!cancelled) setPinyinReady(pinyin !== null); });
    return () => { cancelled = true; };
  }, [needsPinyin, pinyinReady]);
  const needle = query.trim().toLowerCase();
  const filteredItems = useMemo(
    () => (onSnippets ? [] : filterPopupItems(visible, filter, parsed)),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [visible, filter, parsed, onSnippets, pinyinReady],
  );
  const pins = usePopupPins({ items: filteredItems, all: visible, active: filter === "all" && query === "", enabled: pinFavorites, listRef, onPaste: (id, plain) => onPaste(id, plain), onSelect: setSelected });
  const shownItems = pins.items;
  const shownSnippets = onSnippets && needle
    ? snippets.filter((snippet) => `${snippet.title}\n${snippet.text}`.toLowerCase().includes(needle))
    : snippets;
  const count = onSnippets ? shownSnippets.length : shownItems.length;
  const current = Math.min(selected < 0 ? pins.pinned : selected, Math.max(0, count - 1));
  const dayGroupLabels = text.dayGroups;
  const dayGroups = useMemo(() => (wide && !onSnippets ? dayGroupStarts(shownItems.slice(pins.pinned).map((entry) => entry.copiedAt), now).map((start) => (start ? dayGroupLabels[start] : null)) : []), [wide, onSnippets, shownItems, pins.pinned, now, dayGroupLabels]);
  const item = onSnippets ? undefined : shownItems[current];
  const isText = item?.kind === "text";
  const { removeMany } = deletion;
  const recent = useMemo(() => ({ count: (range: RecentRange) => recentItems(visible, range, now).length, remove: (range: RecentRange) => removeMany(recentItems(visible, range, Date.now())), missing: { count: missingItems(visible).length, remove: () => removeMany(missingItems(visible)) } }), [visible, now, removeMany]);
  const pluginActions = usePopupPluginActions(item, locale, mode === "panel");
  const actions = useMemo(
    () => withPluginClipboardActions(withListActions(popupActions(item, capture, handlers, text.actions), item, t.clipboardList, recent), item, locale, { pasteText }, pluginActions),
    [item, capture, handlers, text.actions, t.clipboardList, recent, locale, pasteText, pluginActions],
  );

  useEffect(() => {
    if (pointerPickRef.current) {
      pointerPickRef.current = false;
      return;
    }
    scrollRef.current?.(current);
  }, [current, filter]);

  const selectByPointer = (index: number) => {
    pointerPickRef.current = true;
    setSelected(index);
  };

  const prevModeRef = useRef<Mode>(mode);
  useEffect(() => {
    const prev = prevModeRef.current;
    prevModeRef.current = mode;
    if (prev !== "list" && mode === "list") window.setTimeout(() => inputRef.current?.focus(), 0);
  }, [mode]);

  const backToList = () => setMode("list");
  const openPanel = (page: PanelPage) => { setPanelPage(page); setMode("panel"); };
  const chooseFilter = (next: PopupFilter) => {
    setFilter(next);
    setSelected(-1);
    inputRef.current?.focus();
  };
  const pick = (index: number, plain: boolean, enter = false) => {
    if (onSnippets) {
      if (shownSnippets[index]) onPasteSnippet(shownSnippets[index].id);
    } else if (shownItems[index]) {
      onPaste(shownItems[index].id, plain, enter ? { enter } : undefined);
    }
  };
  const queuing = !onSnippets && queue.rows.length > 0;
  const peek = useSpacePeek(() => setMode((current) => (current === "look" ? "list" : current)), Boolean(onPeek), edits.mark);
  const { cancel: cancelPeek } = peek;
  useEffect(() => {
    if (mode !== "look") cancelPeek();
  }, [mode, cancelPeek]);

  const peekItem = mode === "look" ? item : undefined;
  const { holding: peekHolding, visited: peekStay } = peek;
  useEffect(() => {
    if (!onPeek) return;
    if (!peekItem) {
      onPeek(null);
      return;
    }
    const prefetch = [shownItems[current - 1], shownItems[current + 1]].filter((entry) => entry?.kind === "image" || (entry?.kind === "files" && entry.files?.length === 1 && Boolean(entry.fileImage))).map((entry) => entry.id);
    onPeek({ item: peekItem, holding: peekHolding, prefetch, stay: peekStay });
  }, [onPeek, peekItem, peekHolding, peekStay, shownItems, current]);

  const toggleRecord = () => (pausedNow(capture, now) ? handlers.resume() : handlers.pause(null));

  const onKeyDown = (event: PopupKeyEvent) => {
    if (isImeKey(event)) return;
    const key = event.key;
    const ctrl = isPrimaryKey(event) && !event.altKey;
    if (mode === "look") {
      if (peek.lookKey(event)) return event.preventDefault();
    } else if (mode !== "list") {
      return;
    }
    const handled = () => event.preventDefault();
    if (pins.handleKey(event, current)) return;
    if (key === "Escape") {
      handled();
      if (queue.rows.length > 0) queue.clear();
      else onClose();
    } else if (key === "Tab") {
      handled();
      chooseFilter(nextPopupFilter(filters, filter, event.shiftKey));
    } else if (ctrl && /^[1-9]$/.test(key)) {
      handled();
      const index = pins.pinned + Number(key) - 1;
      if (index >= count) return;
      setSelected(index);
      if (!wide && !onSnippets) setMode("look");
    } else if (ctrl && key.toLowerCase() === "k") {
      handled();
      openPanel("actions");
    } else if (ctrl && key.toLowerCase() === "t" && isText) {
      handled();
      openPanel("transforms");
    } else if (ctrl && key.toLowerCase() === "i" && isText && !item.masked) {
      handled();
      openPanel("ai");
    } else if (ctrl && key.toLowerCase() === "m" && item) {
      handled();
      openPanel("note");
    } else if (ctrl && key.toLowerCase() === "e" && isText) {
      handled();
      setMode("edit");
    } else if (ctrl && key.toLowerCase() === "s" && item) {
      handled();
      onToggleFavorite(item.id);
    } else if (ctrl && key.toLowerCase() === "z" && (deletion.pending || edits.pending || queue.canUndo)) {
      handled();
      if (deletion.pending) deletion.undo();
      else if (edits.pending) edits.undo();
      else queue.undo();
    } else if (ctrl && key === " " && item) {
      handled();
      queue.toggle(item.id);
    } else if (key === "Enter") {
      handled();
      if (queuing) {
        if (ctrl) queue.pasteAll();
        else queue.start();
      } else pick(current, event.shiftKey, ctrl);
    } else if (key === " " && query === "" && !wide && item && mode === "list") {
      handled();
      if (event.repeat) return;
      setMode("look");
      peek.start();
    } else if ((key === "ArrowLeft" || key === "ArrowRight") && query === "" && !ctrl && !event.altKey) {
      handled();
      chooseFilter(nextPopupFilter(filters, filter, key === "ArrowLeft"));
    } else if (key === "Delete" && query === "" && item) {
      handled();
      deletion.remove(item);
    } else {
      const action = popupIndexAfterKey(key, current, count, query === "", pins.pinned);
      if (!action) return;
      handled();
      if (action.paste) pick(action.index, false);
      else setSelected(action.index);
    }
  };

  useStrayKeys({ enabled: ownsWindow, root: rootRef, input: inputRef, active: mode === "list", onKeyDown, onKeyUp: peek.keyUp });

  const chipLabel = (chip: PopupFilter) => popupFilterLabel(chip, t.clipboard);
  const empty = needle ? null : onSnippets ? text.noSnippets : text.empty;
  const editing = mode === "edit" && item && isText;
  const editorActions = {
    onPasteOnce: (value: string) => pasteText(value),
    onSaveInPlace: (value: string) => { if (item) edits.save(item.id, value); backToList(); },
    onSaveAsNew: (value: string) => { saveAsNew(value); backToList(); },
    onCancel: backToList,
  };

  return (
    <section ref={rootRef} className={`clipboard-popup${wide ? " clipboard-popup--wide" : ""}`} aria-label={text.title} onKeyDown={onKeyDown} onKeyUp={peek.keyUp}>
      <div className="clipboard-popup__top">
        <label className="clipboard-popup__search">
          <Search size={15} strokeWidth={2} aria-hidden="true" />
          <input
            ref={inputRef}
            value={query}
            placeholder={text.search}
            aria-label={text.search}
            onChange={(event) => {
              setQuery(event.currentTarget.value);
              setSelected(-1);
            }}
          />
        </label>
        <div className="clipboard-popup__chips" role="tablist" aria-label={text.filters}>
          {filters.map((chip) => (
            <button
              key={chip}
              type="button"
              role="tab"
              tabIndex={-1}
              aria-selected={filter === chip}
              className={`clipboard-popup__chip${chip.startsWith("#") ? " clipboard-popup__chip--tag" : ""}`}
              onClick={() => chooseFilter(chip)}
            >
              {chipLabel(chip)}
            </button>
          ))}
          <kbd className="clipboard-popup__tab-key" aria-hidden="true">Tab</kbd>
        </div>
      </div>
      <ClipboardStatusBars capture={capture} now={now} onResume={handlers.resume} storage={storageNotice} />
      <div className="clipboard-popup__body">
        {count === 0 ? (
          <div className="clipboard-popup__empty" role="status">
            {empty ?? (
              <>
                <strong>{text.noMatch(query.trim())}</strong>
                <span>{text.noMatchHint}</span>
              </>
            )}
          </div>
        ) : (
          <ClipboardPopupList
            listRef={listRef}
            scrollRef={scrollRef}
            label={chipLabel(filter)}
            snippetsLabel={onSnippets ? text.snippetsLabel : null}
            snippets={onSnippets ? shownSnippets : null}
            items={shownItems}
            current={current}
            now={now}
            queue={queue.queued}
            dayGroups={dayGroups}
            pins={pins}
            linkPreview={linkPreview}
            onHover={(index) => mode === "list" && selectByPointer(index)}
            onHoverSnippet={selectByPointer}
            onPasteSnippet={onPasteSnippet}
            onPick={(entry, event) => {
              if (isPrimaryKey(event)) queue.toggle(entry.id);
              else onPaste(entry.id, event.shiftKey);
            }}
            onToggleFavorite={onToggleFavorite}
            onDelete={deletion.remove}
            onMenu={(index) => {
              setSelected(index);
              openPanel("actions");
            }}
          />
        )}
        {wide && (editing ? (
          <ClipboardEditor key={item.id} item={item} overlay={false} {...editorActions} />
        ) : (
          <ClipboardPopupPreview entry={item} snippet={onSnippets ? shownSnippets[current] : undefined} linkPreview={linkPreview} onPasteText={pasteText} />
        ))}
        {!wide && editing && (
          <ClipboardEditor key={item.id} item={item} overlay {...editorActions} />
        )}
        {mode === "look" && item && !onPeek && (
          <div className="clipboard-look" role="dialog" aria-label={text.preview.label}>
            <span className="clipboard-look__close"><kbd>{text.actions.spaceKey}</kbd>{peek.holding ? text.actions.releaseToClose : text.actions.closePreview}</span>
            <ClipboardPopupPreview entry={item} linkPreview={linkPreview} onPasteText={pasteText} />
          </div>
        )}
        {mode === "panel" && (
          <ClipboardActionPanel
            key={`${item?.id ?? ""}-${panelPage}`}
            item={item}
            actions={actions}
            page={panelPage}
            onPage={setPanelPage}
            onClose={backToList}
            onPasteText={pasteText}
            onSaveNote={saveNote}
            items={visible}
            onSetPinKey={setPinKey}
            aiPrompts={aiPrompts}
            onSplit={queue.split}
          />
        )}
      </div>
      {queuing ? (
        <ClipboardQueuePanel rows={queue.rows} canUndo={queue.canUndo} separator={queue.separator} onSeparator={queue.setSeparator} onRemove={queue.remove} onMove={queue.move} onUndo={queue.undo} onClear={queue.clear} onStart={queue.start} onPasteAll={queue.pasteAll} />
      ) : <ClipboardPopupFooter
        onSnippets={onSnippets}
        wide={wide}
        deleted={deletion.pending ? deletedLabel(deletion.pending, t.clipboard) : null}
        edited={edits.pending !== null}
        onUndo={deletion.pending ? deletion.undo : edits.undo}
        notice={notice}
        capture={capture}
        now={now}
        onToggleRecord={toggleRecord}
      />}
    </section>
  );
}
