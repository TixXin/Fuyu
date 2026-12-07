import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ArrowDownUp } from "lucide-react";
import { useTranslation } from "../../i18n";
import { useIslandOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import "./AgentArrangeButton.css";
import { AGENT_SESSION_GROUPS, AGENT_SESSION_SORTS, AGENT_SESSION_VIEWS } from "./agentSettings";
import type { AgentSessionGroup, AgentSessionSort, AgentSessionView } from "./agentSettings";

type MenuPlace = {
  top: number;
  left: number | null;
  anchorRight: number;
  minLeft: number;
  maxRight: number;
  maxWidth: number;
  maxHeight: number | undefined;
  light: boolean;
  root: Element;
};

const MENU_OFFSET = 6;
const EDGE_INSET = 8;
const MIN_MENU_WIDTH = 120;
const MIN_MENU_HEIGHT = 44;

function measureAnchor(trigger: HTMLElement): MenuPlace {
  const anchor = trigger.getBoundingClientRect();
  const panelEl = trigger.closest(".island__expanded") ?? trigger.closest(".island__surface") ?? trigger.closest(".island");
  const panel = panelEl
    ? panelEl.getBoundingClientRect()
    : { left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight };
  const minLeft = panel.left + EDGE_INSET;
  const maxRight = Math.max(minLeft, panel.right - EDGE_INSET);
  const maxWidth = Math.max(MIN_MENU_WIDTH, Math.floor(maxRight - minLeft));
  const top = anchor.bottom + MENU_OFFSET;
  const maxHeight = panel.bottom > top + EDGE_INSET
    ? Math.max(MIN_MENU_HEIGHT, Math.floor(panel.bottom - top - EDGE_INSET))
    : undefined;
  const root = trigger.closest(".stage") ?? document.body;
  const light = trigger.closest(".island-light") !== null && root.closest(".island-light") === null;
  return { top, left: null, anchorRight: anchor.right, minLeft, maxRight, maxWidth, maxHeight, light, root };
}

export function AgentArrangeButton({
  view,
  sort,
  group,
  onChange,
}: {
  view?: AgentSessionView;
  sort: AgentSessionSort;
  group: AgentSessionGroup;
  onChange: (patch: { agentSessionView?: AgentSessionView; agentSessionSort?: AgentSessionSort; agentSessionGroup?: AgentSessionGroup }) => void;
}) {
  const t = useTranslation();
  const text = t.agent.sessions.arrange;
  const [place, setPlace] = useState<MenuPlace | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const open = place !== null;

  const hide = useCallback(() => setPlace(null), []);
  useIslandOverlayDismiss(open, hide);

  const show = useCallback(() => {
    const trigger = buttonRef.current;
    if (!trigger) return;
    setPlace(measureAnchor(trigger));
  }, []);

  const syncPlace = useCallback(() => {
    const trigger = buttonRef.current;
    const menu = menuRef.current;
    if (!trigger || !menu) return;
    const base = measureAnchor(trigger);
    menu.style.maxWidth = `${base.maxWidth}px`;
    const width = menu.getBoundingClientRect().width;
    const maxLeft = Math.max(base.minLeft, base.maxRight - width);
    const left = Math.max(base.minLeft, Math.min(base.anchorRight - width, maxLeft));
    setPlace((prev) => (
      prev &&
      prev.top === base.top &&
      prev.left === left &&
      prev.maxWidth === base.maxWidth &&
      prev.maxHeight === base.maxHeight &&
      prev.light === base.light &&
      prev.root === base.root
        ? prev
        : { ...base, left }
    ));
  }, []);

  useLayoutEffect(() => {
    if (open) syncPlace();
  }, [open, place?.left, view, syncPlace]);

  useEffect(() => {
    if (!open) return;
    const trigger = buttonRef.current;
    const panelEl = trigger?.closest(".island__expanded") ?? trigger?.closest(".island__surface") ?? trigger?.closest(".island");
    const observer = typeof ResizeObserver !== "undefined" && panelEl ? new ResizeObserver(syncPlace) : null;
    if (panelEl) observer?.observe(panelEl);
    const closeOutside = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (target && (buttonRef.current?.contains(target) || menuRef.current?.contains(target))) return;
      hide();
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      hide();
      buttonRef.current?.focus();
    };
    window.addEventListener("pointerdown", closeOutside, true);
    window.addEventListener("keydown", closeOnEscape, true);
    window.addEventListener("blur", hide);
    window.addEventListener("resize", syncPlace);
    return () => {
      observer?.disconnect();
      window.removeEventListener("pointerdown", closeOutside, true);
      window.removeEventListener("keydown", closeOnEscape, true);
      window.removeEventListener("blur", hide);
      window.removeEventListener("resize", syncPlace);
    };
  }, [open, hide, syncPlace]);

  const row = <T extends string>(title: string, values: readonly T[], labels: Record<T, string>, value: T, pick: (value: T) => void) => (
    <div className="agent-arrange__row" role="radiogroup" aria-label={title}>
      <span className="agent-arrange__title">{title}</span>
      {values.map((option) => (
        <button
          key={option}
          type="button"
          role="radio"
          aria-checked={option === value}
          className={`agent-arrange__option${option === value ? " agent-arrange__option--on" : ""}`}
          onClick={() => pick(option)}
        >
          {labels[option]}
        </button>
      ))}
    </div>
  );

  return (
    <div className="agent-arrange" data-window-drag="false">
      <button
        ref={buttonRef}
        className={`icon-button${open ? " agent-arrange__button--open" : ""}`}
        type="button"
        aria-label={text.label}
        title={text.label}
        aria-haspopup="dialog"
        aria-expanded={open}
        onPointerDown={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation();
          if (open) hide();
          else show();
        }}
      >
        <ArrowDownUp size={16} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
      </button>
      {place && createPortal(
        <div
          ref={menuRef}
          className={`agent-arrange__menu${place.light ? " island-light" : ""}`}
          role="dialog"
          aria-label={text.label}
          data-window-drag="false"
          style={{
            top: place.top,
            left: place.left ?? place.minLeft,
            maxWidth: place.maxWidth,
            maxHeight: place.maxHeight,
            visibility: place.left === null ? "hidden" : undefined,
          }}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => event.stopPropagation()}
        >
          {view && row(text.view, AGENT_SESSION_VIEWS, text.viewOptions, view, (agentSessionView) => onChange({ agentSessionView }))}
          {row(text.sort, AGENT_SESSION_SORTS, text.sortOptions, sort, (agentSessionSort) => onChange({ agentSessionSort }))}
          {row(text.group, AGENT_SESSION_GROUPS, text.groupOptions, group, (agentSessionGroup) => onChange({ agentSessionGroup }))}
        </div>,
        place.root,
      )}
    </div>
  );
}
