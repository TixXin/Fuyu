import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Ellipsis } from "lucide-react";
import { useTranslation } from "../../i18n";
import { useIslandOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import { NOTCH_MENU_INSET, notchHeaderMenuMaxHeight } from "./notchHeaderOverflow";
import type { IslandPage } from "./types";
import type { SpotlightProps } from "./usePluginSpotlight";
import "./NotchHeaderMore.css";

export type NotchHeaderMoreItem = {
  id: IslandPage;
  label: string;
  shortcut: string | null;
  icon: ReactNode;
  active: boolean;
  spotlight?: SpotlightProps;
};

type MenuPlace = {
  top: number;
  left: number | null;
  maxHeight: number;
  anchorLeft: number;
  minLeft: number;
  maxRight: number;
  root: Element;
};

const MENU_OFFSET = 6;
const EDGE_INSET = NOTCH_MENU_INSET;

export function NotchHeaderMore({
  items,
  page,
  isExpanded = true,
  buttonRef,
  onSelect,
}: {
  items: readonly NotchHeaderMoreItem[];
  page: IslandPage;
  isExpanded?: boolean;
  buttonRef?: (element: HTMLButtonElement | null) => void;
  onSelect: (page: IslandPage) => void;
}) {
  const copy = useTranslation().island;
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [place, setPlace] = useState<MenuPlace | null>(null);
  const focusOnOpenRef = useRef(false);
  const open = place !== null;
  const hasActive = items.some((item) => item.active);
  const spotlight = items.find((item) => item.spotlight)?.spotlight;

  const setTrigger = useCallback((element: HTMLButtonElement | null) => {
    triggerRef.current = element;
    buttonRef?.(element);
  }, [buttonRef]);

  const hide = useCallback(() => setPlace(null), []);
  useIslandOverlayDismiss(open, hide);

  const show = useCallback((focusItem = false) => {
    const trigger = triggerRef.current;
    if (!trigger || !isExpanded) return;
    focusOnOpenRef.current = focusItem;
    const anchor = trigger.getBoundingClientRect();
    const panel = (trigger.closest(".island__expanded") ?? trigger.closest(".island") ?? trigger).getBoundingClientRect();
    const top = anchor.bottom + MENU_OFFSET;
    setPlace({
      top,
      left: null,
      maxHeight: notchHeaderMenuMaxHeight(panel.bottom, top, EDGE_INSET),
      anchorLeft: anchor.left,
      minLeft: panel.left + EDGE_INSET,
      maxRight: panel.right - EDGE_INSET,
      root: trigger.closest(".stage") ?? document.body,
    });
  }, [isExpanded]);

  useEffect(() => {
    setPlace(null);
  }, [page, items.length, isExpanded]);

  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!place || !menu || place.left !== null) return;
    const width = menu.getBoundingClientRect().width;
    const maxLeft = Math.max(place.minLeft, place.maxRight - width);
    const left = Math.max(place.minLeft, Math.min(place.anchorLeft, maxLeft));
    setPlace({ ...place, left });
  }, [place]);

  useEffect(() => {
    if (!place || place.left === null || !focusOnOpenRef.current) return;
    focusOnOpenRef.current = false;
    const menu = menuRef.current;
    (menu?.querySelector<HTMLButtonElement>("[aria-current='page']") ?? menu?.querySelector<HTMLButtonElement>("button"))?.focus();
  }, [place]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (target instanceof Node && (triggerRef.current?.contains(target) || menuRef.current?.contains(target))) return;
      hide();
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      hide();
      triggerRef.current?.focus({ preventScroll: true });
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, hide]);

  const onTriggerKey = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "Escape" && open) {
      event.stopPropagation();
      hide();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (open) menuRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
      else show(true);
    }
  };

  const onMenuKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      hide();
      triggerRef.current?.focus({ preventScroll: true });
      return;
    }
    if (event.key === "Tab") {
      event.preventDefault();
      event.stopPropagation();
      hide();
      triggerRef.current?.focus({ preventScroll: true });
      return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const buttons = [...(menuRef.current?.querySelectorAll<HTMLButtonElement>("button") ?? [])];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const last = buttons.length - 1;
    const down = event.key === "ArrowDown";
    const next = event.key === "Home" ? 0 : event.key === "End" ? last : at < 0 ? (down ? 0 : last) : (at + (down ? 1 : last)) % buttons.length;
    buttons[next]?.focus();
  };

  return (
    <>
      <button
        ref={setTrigger}
        className={`island__header-more${hasActive ? " island__header-more--active" : ""}`}
        type="button"
        aria-label={copy.headerMore(items.length)}
        aria-haspopup="menu"
        aria-expanded={open}
        onPointerDown={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation();
          if (open) hide();
          else show(event.detail === 0);
        }}
        onKeyDown={onTriggerKey}
        {...spotlight}
      >
        <Ellipsis size={13} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
        <span>+{items.length}</span>
      </button>
      {place && createPortal(
        <div
          ref={menuRef}
          className="island-header-more-menu"
          role="menu"
          aria-label={copy.headerMoreMenu}
          style={{ top: place.top, left: place.left ?? place.anchorLeft, maxHeight: place.maxHeight, visibility: place.left === null ? "hidden" : undefined }}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => event.stopPropagation()}
          onKeyDown={onMenuKey}
        >
          {items.map((item) => (
            <button
              key={item.id}
              className={`island-header-more-menu__item${item.active ? " island-header-more-menu__item--active" : ""}`}
              type="button"
              role="menuitem"
              data-page={item.id}
              aria-current={item.active ? "page" : undefined}
              onClick={(event) => {
                event.stopPropagation();
                hide();
                onSelect(item.id);
              }}
            >
              <span className="island-header-more-menu__icon" aria-hidden="true">{item.icon}</span>
              <span className="island-header-more-menu__label">{item.label}</span>
              {item.shortcut && <span className="island-header-more-menu__shortcut">{item.shortcut}</span>}
            </button>
          ))}
        </div>,
        place.root,
      )}
    </>
  );
}
