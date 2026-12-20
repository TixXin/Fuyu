import { useCallback, useEffect, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, SlidersHorizontal, Trash2 } from "lucide-react";
import { RowMenu, type RowMenuGroup } from "../../components/list/RowMenu";
import { ViewPillContent } from "../../components/list/ViewPill";
import { useTranslation } from "../../i18n";
import type { ClipboardHistorySettings, ClipboardSecretHandling } from "./api";
import type { ClipboardView } from "./useClipboardHistoryList";

const SECRET_MODES: readonly ClipboardSecretHandling[] = ["mask", "skip", "keep"];

function isScrollableX(node: HTMLElement): boolean {
  const overflowX = window.getComputedStyle(node).overflowX;
  return overflowX === "auto" || overflowX === "scroll";
}

export function ClipboardPanelHeader({
  view,
  query,
  tags,
  itemCount,
  isConfirmingClear,
  extras = [],
  settings,
  onUpdateSettings,
  onViewChange,
  onTag,
  onClear,
}: {
  view: ClipboardView;
  query: string;
  tags: string[];
  itemCount: number;
  isConfirmingClear: boolean;
  extras?: { key: string; label: string; pressed: boolean; onSelect: () => void }[];
  settings?: Pick<ClipboardHistorySettings, "secrets" | "pinFavorites">;
  onUpdateSettings?: (patch: Partial<ClipboardHistorySettings>) => void;
  onViewChange: (view: ClipboardView) => void;
  onTag: (tag: string) => void;
  onClear: () => void;
}) {
  const t = useTranslation();
  const text = t.clipboard;
  const chipsRef = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ start: false, end: false });
  const views: [ClipboardView, string][] = [["all", text.all], ["favorites", text.favorites], ["images", text.images], ["files", text.files]];
  const tagQuery = query.trim().toLowerCase();
  const activeExtra = extras.find((extra) => extra.pressed)?.key ?? "";
  const inExtra = activeExtra.length > 0;
  const secrets = settings?.secrets ?? "mask";
  const pinFavorites = settings?.pinFavorites !== false;
  const viewMenu = text.viewMenu;
  const viewGroups: RowMenuGroup[] = [
    {
      key: "secrets",
      label: viewMenu.secretsGroup,
      selection: "radio",
      keepOpen: true,
      items: SECRET_MODES.map((mode) => ({
        key: `secrets:${mode}`,
        label: viewMenu.secrets[mode],
        selected: secrets === mode,
        onSelect: () => onUpdateSettings?.({ secrets: mode }),
      })),
    },
    {
      key: "display",
      label: viewMenu.displayGroup,
      selection: "checkbox",
      keepOpen: true,
      items: [
        {
          key: "pin-favorites",
          label: viewMenu.pinFavorites,
          selected: pinFavorites,
          onSelect: () => onUpdateSettings?.({ pinFavorites: !pinFavorites }),
        },
      ],
    },
  ];
  const hasCustomView = secrets !== "mask" || !pinFavorites;
  const viewSummary = `${viewMenu.label} · ${viewMenu.secretsShort[secrets]}`;

  useEffect(() => {
    const node = chipsRef.current;
    if (!node) return;
    let frame = 0;
    const measure = () => {
      if (!isScrollableX(node)) {
        setEdges((old) => (old.start || old.end ? { start: false, end: false } : old));
        return;
      }
      const box = node.getBoundingClientRect();
      const first = node.firstElementChild?.getBoundingClientRect();
      const last = node.lastElementChild?.getBoundingClientRect();
      const start = first ? first.left < box.left - 1 : false;
      const end = last ? last.right > box.right + 1 : false;
      setEdges((old) => (old.start === start && old.end === end ? old : { start, end }));
    };
    const scheduleMeasure = () => {
      if (frame !== 0) return;
      frame = window.requestAnimationFrame(() => {
        frame = 0;
        measure();
      });
    };
    const onWheel = (event: WheelEvent) => {
      if (!isScrollableX(node) || node.scrollWidth <= node.clientWidth + 1) return;
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
      event.preventDefault();
      node.scrollLeft += event.deltaY;
      scheduleMeasure();
    };
    measure();
    node.addEventListener("scroll", scheduleMeasure, { passive: true });
    node.addEventListener("wheel", onWheel, { passive: false });
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => {
      if (frame !== 0) window.cancelAnimationFrame(frame);
      node.removeEventListener("scroll", scheduleMeasure);
      node.removeEventListener("wheel", onWheel);
      observer.disconnect();
    };
  }, [extras.length, inExtra, tags.length]);

  useEffect(() => {
    const node = chipsRef.current;
    if (!node || !isScrollableX(node)) return;
    node.querySelector<HTMLElement>("[aria-pressed='true']")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [activeExtra, tagQuery, view]);

  const scrollChips = useCallback((direction: -1 | 1) => {
    const node = chipsRef.current;
    if (!node) return;
    const step = Math.max(96, Math.round(node.clientWidth * 0.72)) * direction;
    const reduced = typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduced || typeof node.scrollBy !== "function") {
      node.scrollLeft += step;
      return;
    }
    node.scrollBy({ left: step, behavior: "smooth" });
  }, []);

  return (
    <header className="island-list-bar">
      {edges.start && (
        <button
          type="button"
          className="island-list-chips-cue"
          data-chips-scroll="prev"
          aria-label={text.scrollTabsPrev}
          onClick={() => scrollChips(-1)}
        >
          <ChevronLeft size={13} strokeWidth={2.2} aria-hidden="true" />
        </button>
      )}
      <div
        ref={chipsRef}
        className="island-list-chips"
        role="group"
        aria-label={text.segments}
        data-fade-start={edges.start || undefined}
        data-fade-end={edges.end || undefined}
      >
        {views.map(([key, label]) => (
          <button key={key} className="island-list-chip" type="button" aria-pressed={!inExtra && view === key && !tagQuery.startsWith("#")} onClick={() => onViewChange(key)}>
            {label}
          </button>
        ))}
        {extras.map((extra) => (
          <button key={extra.key} className="island-list-chip" type="button" aria-pressed={extra.pressed} onClick={extra.onSelect}>
            {extra.label}
          </button>
        ))}
        {!inExtra && tags.map((tag) => (
          <button key={tag} className="island-list-chip island-list-chip--tag" type="button" aria-label={text.filterByTag(tag)} aria-pressed={tagQuery === `#${tag.toLowerCase()}`} onClick={() => onTag(tag)}>
            #{tag}
          </button>
        ))}
      </div>
      {edges.end && (
        <button
          type="button"
          className="island-list-chips-cue"
          data-chips-scroll="next"
          aria-label={text.scrollTabsNext}
          onClick={() => scrollChips(1)}
        >
          <ChevronRight size={13} strokeWidth={2.2} aria-hidden="true" />
        </button>
      )}
      {!inExtra && <span className="island-list-count">{itemCount}</span>}
      {!inExtra && onUpdateSettings && (
        <RowMenu label={viewSummary} groups={viewGroups} buttonClassName="island-view-pill clipboard-view-pill">
          <ViewPillContent
            icon={<SlidersHorizontal size={12} strokeWidth={2} aria-hidden="true" />}
            label={viewMenu.short}
            activeDot={hasCustomView}
          />
        </RowMenu>
      )}
      {!inExtra && <RowMenu
        label={t.common.more}
        items={[
          {
            key: "clear",
            label: isConfirmingClear ? text.confirmClear : text.clearHistory,
            icon: <Trash2 size={14} strokeWidth={2} />,
            danger: true,
            disabled: itemCount === 0,
            keepOpen: !isConfirmingClear,
            confirming: isConfirmingClear,
            onSelect: onClear,
          },
        ]}
      />}
    </header>
  );
}
