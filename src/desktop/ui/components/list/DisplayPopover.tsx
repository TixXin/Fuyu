import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Check, RotateCcw } from "lucide-react";
import { useIslandOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import "./DisplayPopover.css";
import "./IslandListOnyx.css";

export type DisplayPopoverOption = {
  value: string;
  label: string;
};

export type DisplayPopoverRow = {
  key: string;
  title: string;
  hideTitle?: boolean;
  value: string;
  options: readonly DisplayPopoverOption[];
  onSelect: (value: string) => void;
};

export type DisplayPopoverToggle = {
  key: string;
  label: string;
  checked: boolean;
  badge?: string;
  badgeClassName?: string;
  badgeOnClassName?: string;
  onToggle: () => void;
};

export type DisplayPopoverTriggerArgs = {
  ref: RefObject<HTMLButtonElement | null>;
  open: boolean;
  toggle: (focusPopover?: boolean) => void;
  openWithKeyboard: () => void;
};

type MenuPlace = {
  top: number;
  left: number | null;
  maxWidth: number;
  maxHeight: number;
  anchorTop: number;
  anchorBottom: number;
  anchorRight: number;
  minTop: number;
  maxBottom: number;
  minLeft: number;
  maxRight: number;
  root: Element;
  measured: boolean;
};

const MENU_OFFSET = 6;
const EDGE_INSET = 8;
const DEFAULT_MAX_HEIGHT = 280;
const MIN_MENU_WIDTH = 160;
const MIN_MENU_HEIGHT = 80;
const FOCUSABLE_SELECTOR = "[role='radio'][tabindex='0'], [role='switch'], .display-popover__reset";

export function DisplayPopover({
  label,
  header,
  rows,
  toggles,
  reset,
  className,
  menuClassName,
  rowClassName,
  titleClassName,
  optionClassName,
  optionOnClassName,
  footerClassName,
  toggleClassName,
  toggleOnClassName,
  renderTrigger,
}: {
  label: string;
  header?: ReactNode;
  rows: readonly DisplayPopoverRow[];
  toggles?: readonly DisplayPopoverToggle[];
  reset?: { label: string; visible: boolean; onReset: () => void };
  className?: string;
  menuClassName?: string;
  rowClassName?: string;
  titleClassName?: string;
  optionClassName?: string;
  optionOnClassName?: string;
  footerClassName?: string;
  toggleClassName?: string;
  toggleOnClassName?: string;
  renderTrigger: (args: DisplayPopoverTriggerArgs) => ReactNode;
}) {
  const [place, setPlace] = useState<MenuPlace | null>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const focusOnOpenRef = useRef(false);
  const open = place !== null;

  const hide = useCallback(() => setPlace(null), []);
  useIslandOverlayDismiss(open, hide);

  const show = useCallback((focusPopover = false) => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    focusOnOpenRef.current = focusPopover;
    const anchor = trigger.getBoundingClientRect();
    const surface = trigger.closest(".island__expanded") ?? trigger.closest(".island__surface") ?? trigger.closest(".island") ?? document.documentElement;
    const panel = surface.getBoundingClientRect();
    const minTop = Math.max(0, panel.top) + EDGE_INSET;
    const maxBottom = Math.min(window.innerHeight, panel.bottom) - EDGE_INSET;
    const minLeft = Math.max(0, panel.left) + EDGE_INSET;
    const maxRight = Math.min(window.innerWidth, panel.right) - EDGE_INSET;
    const top = anchor.bottom + MENU_OFFSET;
    setPlace({
      top,
      left: null,
      maxWidth: Math.max(MIN_MENU_WIDTH, Math.floor(maxRight - minLeft)),
      maxHeight: maxBottom > top ? Math.max(MIN_MENU_HEIGHT, Math.floor(maxBottom - top)) : Math.max(MIN_MENU_HEIGHT, Math.floor(maxBottom - minTop) || DEFAULT_MAX_HEIGHT),
      anchorTop: anchor.top,
      anchorBottom: anchor.bottom,
      anchorRight: anchor.right,
      minTop,
      maxBottom: Math.max(minTop, maxBottom),
      minLeft,
      maxRight: Math.max(minLeft + MIN_MENU_WIDTH, maxRight),
      root: trigger.closest(".island-taskbar-panel") ?? trigger.closest(".stage") ?? document.body,
      measured: false,
    });
  }, []);

  const toggle = useCallback((focusPopover = false) => {
    if (open) hide();
    else show(focusPopover);
  }, [open, hide, show]);

  const openWithKeyboard = useCallback(() => {
    if (!open) show(true);
  }, [open, show]);

  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!place || !menu || place.measured) return;
    const rect = menu.getBoundingClientRect();
    const maxLeft = Math.max(place.minLeft, place.maxRight - rect.width);
    const left = Math.max(place.minLeft, Math.min(place.anchorRight - rect.width, maxLeft));
    const below = place.anchorBottom + MENU_OFFSET;
    const above = place.anchorTop - MENU_OFFSET - rect.height;
    const top = below + rect.height <= place.maxBottom
      ? below
      : above >= place.minTop
        ? above
        : Math.max(place.minTop, place.maxBottom - rect.height);
    const maxHeight = Math.max(MIN_MENU_HEIGHT, Math.floor(place.maxBottom - top));
    setPlace({ ...place, left, top, maxHeight, measured: true });
  }, [place]);

  useEffect(() => {
    if (!place?.measured || !focusOnOpenRef.current) return;
    focusOnOpenRef.current = false;
    menuRef.current?.querySelector<HTMLButtonElement>(FOCUSABLE_SELECTOR)?.focus({ preventScroll: true });
  }, [place?.measured]);

  useEffect(() => {
    if (!open) return;
    const closeOutside = (event: PointerEvent) => {
      const target = event.target;
      if (target instanceof Node && (triggerRef.current?.contains(target) || menuRef.current?.contains(target))) return;
      hide();
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        hide();
        triggerRef.current?.focus({ preventScroll: true });
        return;
      }
      if (event.key === "Tab") {
        const target = event.target;
        const menu = menuRef.current;
        if (!(target instanceof HTMLElement) || !menu?.contains(target)) return;
        const focusables = [...menu.querySelectorAll<HTMLButtonElement>(FOCUSABLE_SELECTOR)].filter((el) => !el.disabled);
        const index = focusables.indexOf(target as HTMLButtonElement);
        if ((event.shiftKey && index <= 0) || (!event.shiftKey && index === focusables.length - 1)) {
          event.preventDefault();
          hide();
          triggerRef.current?.focus({ preventScroll: true });
        }
      }
    };
    window.addEventListener("pointerdown", closeOutside, true);
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("blur", hide);
    window.addEventListener("resize", hide);
    return () => {
      window.removeEventListener("pointerdown", closeOutside, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("blur", hide);
      window.removeEventListener("resize", hide);
    };
  }, [open, hide]);

  const onRadioKeyDown = (row: DisplayPopoverRow, index: number, event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const count = row.options.length;
    if (count === 0) return;
    const next =
      event.key === "ArrowRight" || event.key === "ArrowDown" ? (index + 1) % count
      : event.key === "ArrowLeft" || event.key === "ArrowUp" ? (index - 1 + count) % count
      : event.key === "Home" ? 0
      : event.key === "End" ? count - 1
      : null;
    if (next === null) return;
    event.preventDefault();
    event.stopPropagation();
    const nextOption = row.options[next];
    row.onSelect(nextOption.value);
    const group = event.currentTarget.closest("[role='radiogroup']");
    const radios = group?.querySelectorAll<HTMLButtonElement>("[role='radio']");
    radios?.[next]?.focus({ preventScroll: true });
  };

  const hasFooter = Boolean((toggles && toggles.length > 0) || reset?.visible);

  return (
    <div className={`display-popover${className ? ` ${className}` : ""}`} data-window-drag="false">
      {renderTrigger({ ref: triggerRef, open, toggle, openWithKeyboard })}
      {place && createPortal(
        <div
          ref={menuRef}
          className={`display-popover__menu${menuClassName ? ` ${menuClassName}` : ""}`}
          role="dialog"
          aria-label={label}
          style={{
            top: place.top,
            left: place.left ?? place.minLeft,
            maxWidth: place.maxWidth,
            maxHeight: place.maxHeight,
            visibility: place.measured ? undefined : "hidden",
          }}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => event.stopPropagation()}
        >
          {header}
          {rows.map((row) => {
            const activeIndex = Math.max(0, row.options.findIndex((option) => option.value === row.value));
            return (
              <div key={row.key} className={`display-popover__row${rowClassName ? ` ${rowClassName}` : ""}`} role="radiogroup" aria-label={row.title}>
                {!row.hideTitle && <span className={`display-popover__title${titleClassName ? ` ${titleClassName}` : ""}`}>{row.title}</span>}
                {row.options.map((option, index) => {
                  const active = option.value === row.value;
                  const classes = [
                    "display-popover__option",
                    optionClassName,
                    active ? "display-popover__option--on" : "",
                    active ? optionOnClassName : "",
                  ].filter(Boolean).join(" ");
                  return (
                    <button
                      key={option.value}
                      type="button"
                      role="radio"
                      aria-checked={active}
                      tabIndex={index === activeIndex ? 0 : -1}
                      className={classes}
                      onClick={() => row.onSelect(option.value)}
                      onKeyDown={(event) => onRadioKeyDown(row, index, event)}
                    >
                      {option.label}
                    </button>
                  );
                })}
              </div>
            );
          })}
          {hasFooter && (
            <div className={`display-popover__footer${footerClassName ? ` ${footerClassName}` : ""}`}>
              {toggles?.map((item) => {
                const classes = [
                  "display-popover__toggle",
                  toggleClassName,
                  item.checked ? "display-popover__toggle--on" : "",
                  item.checked ? toggleOnClassName : "",
                ].filter(Boolean).join(" ");
                const badgeClasses = [
                  item.badgeClassName,
                  item.checked ? item.badgeOnClassName : "",
                ].filter(Boolean).join(" ");
                return (
                  <button
                    key={item.key}
                    type="button"
                    role="switch"
                    aria-checked={item.checked}
                    className={classes}
                    onClick={item.onToggle}
                  >
                    {item.badge === undefined ? (
                      <>
                        <Check size={12} strokeWidth={2.4} className="display-popover__toggle-mark" aria-hidden="true" />
                        <span>{item.label}</span>
                      </>
                    ) : (
                      <>
                        <span>{item.label}</span>
                        <span className={badgeClasses}>{item.badge}</span>
                      </>
                    )}
                  </button>
                );
              })}
              {reset?.visible && (
                <button
                  type="button"
                  className="display-popover__reset"
                  onClick={reset.onReset}
                >
                  <RotateCcw size={11} strokeWidth={2} aria-hidden="true" />
                  <span>{reset.label}</span>
                </button>
              )}
            </div>
          )}
        </div>,
        place.root,
      )}
    </div>
  );
}
