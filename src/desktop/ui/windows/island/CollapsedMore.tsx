import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "../../i18n";
import { useIslandOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import { setIslandOverflowRect } from "./api";
import { collapsedFit } from "./collapsedFitStore";
import { MORE_CHIP_CLASS } from "./useCollapsedOverflow";
import { useCollapsedSpotlight } from "./usePluginSpotlight";
import type { IslandPage } from "./types";
import "./CollapsedMore.css";

export type CollapsedMoreRow = { id: string; name: string; page: IslandPage | null };
export type CollapsedMoreText = { id: string; node: ReactNode; page: IslandPage | null };

const FOCUSABLE = "button, [data-more-text]";
const NO_TEXTS: readonly CollapsedMoreText[] = [];

const OPEN_DELAY_MS = 150;
const CLOSE_DELAY_MS = 220;
const PANEL_OFFSET = 6;
const EDGE = 8;
const CHIP_FIT_ID = "overflow:chip";
const CHIP_FIT_WIDTH = 28;

type Place = { top: number; left: number | null; center: number; root: Element };

export function CollapsedMore({ rows, texts = NO_TEXTS, onOpenPage, reserve = false, hidden = false }: { rows: readonly CollapsedMoreRow[]; texts?: readonly CollapsedMoreText[]; onOpenPage: (page: IslandPage) => void; reserve?: boolean; hidden?: boolean }) {
  const copy = useTranslation().island;
  const chipRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const timerRef = useRef<number | undefined>(undefined);
  const [place, setPlace] = useState<Place | null>(null);
  const open = place !== null;
  const spotlight = useCollapsedSpotlight(rows.map((row) => row.id));
  const count = rows.length + texts.length;

  const cancel = () => window.clearTimeout(timerRef.current);
  const show = useCallback(() => {
    const chip = chipRef.current;
    if (!chip || hidden) return;
    const anchor = chip.getBoundingClientRect();
    const island = (chip.closest(".island") ?? chip).getBoundingClientRect();
    setPlace({ top: island.bottom + PANEL_OFFSET, left: null, center: anchor.left + anchor.width / 2, root: chip.closest(".stage") ?? document.body });
  }, [hidden]);
  const hide = useCallback(() => {
    window.clearTimeout(timerRef.current);
    setPlace(null);
  }, []);
  useLayoutEffect(() => {
    if (hidden) hide();
  }, [hidden, hide]);
  useIslandOverlayDismiss(open, hide);
  const later = (run: () => void, delay: number) => {
    cancel();
    timerRef.current = window.setTimeout(run, delay);
  };

  useEffect(() => () => window.clearTimeout(timerRef.current), []);

  useEffect(() => {
    if (!reserve) return;
    collapsedFit.report(CHIP_FIT_ID, CHIP_FIT_WIDTH);
    return () => collapsedFit.drop(CHIP_FIT_ID);
  }, [reserve]);

  useLayoutEffect(() => {
    const panel = panelRef.current;
    if (!place || !panel || place.left !== null) return;
    const width = panel.getBoundingClientRect().width;
    const left = Math.max(EDGE, Math.min(place.center - width / 2, window.innerWidth - width - EDGE));
    setPlace({ ...place, left });
  }, [place]);

  useEffect(() => {
    const panel = panelRef.current;
    if (!open || !panel) return;
    const send = () => {
      const rect = panel.getBoundingClientRect();
      void setIslandOverflowRect({ x: rect.x, y: rect.y, width: rect.width, height: rect.height }).catch(() => undefined);
    };
    send();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(send);
    observer?.observe(panel);
    return () => {
      observer?.disconnect();
      void setIslandOverflowRect(null).catch(() => undefined);
    };
  }, [open, place?.left]);

  const pick = (row: { page: IslandPage | null }) => {
    hide();
    if (row.page) onOpenPage(row.page);
  };
  const onChipKey = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "Escape" && open) {
      event.stopPropagation();
      hide();
    } else if (event.key === "ArrowDown" && open) {
      event.preventDefault();
      panelRef.current?.querySelector<HTMLElement>(FOCUSABLE)?.focus();
    }
  };
  const onPanelKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      hide();
      chipRef.current?.focus();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const buttons = [...(panelRef.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])];
    const at = buttons.indexOf(document.activeElement as HTMLElement);
    buttons[(at + (event.key === "ArrowDown" ? 1 : buttons.length - 1)) % Math.max(buttons.length, 1)]?.focus();
  };

  return (
    <>
      <button
        ref={chipRef}
        className={MORE_CHIP_CLASS}
        type="button"
        aria-label={copy.overflowMore(count)}
        aria-haspopup="menu"
        aria-expanded={open}
        onPointerEnter={() => later(show, OPEN_DELAY_MS)}
        onPointerLeave={() => later(hide, CLOSE_DELAY_MS)}
        onClick={(event) => {
          event.stopPropagation();
          cancel();
          if (open) hide();
          else show();
        }}
        onKeyDown={onChipKey}
        {...spotlight}
      >
        +{count}
      </button>
      {place && createPortal(
        <div
          ref={panelRef}
          className="island-more-panel"
          role="menu"
          aria-label={copy.overflowPanel}
          style={{ top: place.top, left: place.left ?? place.center, visibility: place.left === null ? "hidden" : undefined }}
          onPointerEnter={cancel}
          onPointerLeave={() => later(hide, CLOSE_DELAY_MS)}
          onKeyDown={onPanelKey}
        >
          {texts.map((text) => (
            <div
              key={text.id}
              className="island-more-panel__text"
              role="menuitem"
              tabIndex={-1}
              data-more-text=""
              data-item={text.id}
              aria-disabled={text.page ? undefined : true}
              onClick={() => pick(text)}
              onKeyDown={(event) => {
                if (event.key !== "Enter" && event.key !== " ") return;
                event.preventDefault();
                pick(text);
              }}
            >
              {text.node}
            </div>
          ))}
          {texts.length > 0 && rows.length > 0 ? <hr className="island-more-panel__rule" /> : null}
          {rows.map((row) => row.page ? (
            <button key={row.id} className="island-more-panel__row" type="button" role="menuitem" onClick={() => pick(row)}>{row.name}</button>
          ) : (
            <span key={row.id} className="island-more-panel__row island-more-panel__row--plain" role="menuitem" aria-disabled="true">{row.name}</span>
          ))}
        </div>,
        place.root,
      )}
    </>
  );
}
