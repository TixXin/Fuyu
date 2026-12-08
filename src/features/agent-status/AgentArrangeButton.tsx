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
  maxWidth: number;
  maxHeight: number;
  anchorRight: number;
  minLeft: number;
  maxRight: number;
  root: Element;
};

const MENU_OFFSET = 6;
const EDGE_INSET = 8;
const DEFAULT_MAX_HEIGHT = 280;
const MIN_MENU_WIDTH = 160;
const MIN_MENU_HEIGHT = 80;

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
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const open = place !== null;

  const hide = useCallback(() => setPlace(null), []);
  useIslandOverlayDismiss(open, hide);

  const show = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const anchor = trigger.getBoundingClientRect();
    const panel = (trigger.closest(".island__expanded") ?? trigger.closest(".island") ?? document.documentElement).getBoundingClientRect();
    const top = anchor.bottom + MENU_OFFSET;
    const minLeft = panel.left + EDGE_INSET;
    const maxRight = panel.right - EDGE_INSET;
    setPlace({
      top,
      left: null,
      maxWidth: Math.max(MIN_MENU_WIDTH, Math.floor(maxRight - minLeft)),
      maxHeight: panel.bottom > top + EDGE_INSET ? Math.max(MIN_MENU_HEIGHT, Math.floor(panel.bottom - top - EDGE_INSET)) : DEFAULT_MAX_HEIGHT,
      anchorRight: anchor.right,
      minLeft,
      maxRight,
      root: trigger.closest(".island-taskbar-panel") ?? trigger.closest(".stage") ?? document.body,
    });
  }, []);

  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!place || !menu || place.left !== null) return;
    const width = menu.getBoundingClientRect().width;
    const maxLeft = Math.max(place.minLeft, place.maxRight - width);
    const left = Math.max(place.minLeft, Math.min(place.anchorRight - width, maxLeft));
    setPlace({ ...place, left });
  }, [place]);

  useEffect(() => {
    if (!open) return;
    const closeOutside = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (target && (triggerRef.current?.contains(target) || menuRef.current?.contains(target))) return;
      hide();
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      hide();
      triggerRef.current?.focus();
    };
    window.addEventListener("pointerdown", closeOutside, true);
    window.addEventListener("keydown", closeOnEscape, true);
    window.addEventListener("blur", hide);
    window.addEventListener("resize", hide);
    return () => {
      window.removeEventListener("pointerdown", closeOutside, true);
      window.removeEventListener("keydown", closeOnEscape, true);
      window.removeEventListener("blur", hide);
      window.removeEventListener("resize", hide);
    };
  }, [open, hide]);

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
        ref={triggerRef}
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
          className="agent-arrange__menu"
          role="dialog"
          aria-label={text.label}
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
