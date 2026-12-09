import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Check, MoreHorizontal } from "lucide-react";
import { useIslandOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import "./RowMenu.css";

export type RowMenuSelection = "radio" | "checkbox";
export type RowMenuItemRole = "menuitem" | "menuitemradio" | "menuitemcheckbox";

export type RowMenuItem = {
  key: string;
  label: string;
  icon?: ReactNode;
  role?: RowMenuItemRole;
  selected?: boolean;
  danger?: boolean;
  disabled?: boolean;
  keepOpen?: boolean;
  confirming?: boolean;
  dataMenuItem?: string;
  onSelect: () => void;
};

export type RowMenuGroup = {
  key: string;
  label?: string;
  selection?: RowMenuSelection;
  keepOpen?: boolean;
  items: readonly RowMenuItem[];
};

type RowMenuProps = {
  label: string;
  tooltip?: boolean;
  selection?: RowMenuSelection;
  keepOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
  buttonClassName?: string;
  triggerRef?: RefObject<HTMLButtonElement | null>;
  footer?: ReactNode;
  children?: ReactNode;
} & (
  | { items: readonly RowMenuItem[]; groups?: undefined }
  | { groups: readonly RowMenuGroup[]; items?: undefined }
);

const MENU_WIDTH = 200;
const EDGE = 8;
const MENU_AREA = ".island__surface";
const MENU_ITEM_SELECTOR = "[role='menuitem']:not(:disabled), [role='menuitemradio']:not(:disabled), [role='menuitemcheckbox']:not(:disabled)";

function menuArea(anchor: HTMLElement) {
  const box = anchor.closest(MENU_AREA)?.getBoundingClientRect();
  const top = Math.max(0, box?.top ?? 0) + EDGE;
  const bottom = Math.min(window.innerHeight, box?.bottom ?? window.innerHeight) - EDGE;
  const left = Math.max(0, box?.left ?? 0) + EDGE;
  const right = Math.max(left + MENU_WIDTH, Math.min(window.innerWidth, box?.right ?? window.innerWidth) - EDGE);
  return { top, bottom: Math.max(top, bottom), left, right };
}

function resolveRole(item: RowMenuItem, selection?: RowMenuSelection): RowMenuItemRole {
  if (item.role) return item.role;
  if (selection === "radio") return "menuitemradio";
  if (selection === "checkbox") return "menuitemcheckbox";
  return "menuitem";
}

export function RowMenu({
  label,
  items,
  groups,
  tooltip = true,
  selection,
  keepOpen = false,
  onOpenChange,
  buttonClassName,
  triggerRef,
  footer,
  children,
}: RowMenuProps) {
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState<{ left: number; top: number; maxHeight: number; ink: string; fill: string } | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const focusOnOpenRef = useRef(false);
  const menuId = useId();
  const visibleGroups = groups?.filter((group) => group.items.length > 0);

  const setMenuOpen = (next: boolean, focusMenu = false) => {
    focusOnOpenRef.current = next && focusMenu;
    setOpen(next);
    onOpenChange?.(next);
  };

  useIslandOverlayDismiss(open, () => setMenuOpen(false));

  useLayoutEffect(() => {
    if (!open || !buttonRef.current) return;
    const button = buttonRef.current.getBoundingClientRect();
    const height = menuRef.current?.offsetHeight ?? 0;
    const area = menuArea(buttonRef.current);
    const below = button.bottom + 4;
    const above = button.top - 4 - height;
    const top = below + height <= area.bottom
      ? below
      : above >= area.top
        ? above
        : Math.max(area.top, area.bottom - height);
    const left = Math.max(area.left, Math.min(button.right - MENU_WIDTH, area.right - MENU_WIDTH));
    const style = getComputedStyle(buttonRef.current);
    setPlace({
      left,
      top,
      maxHeight: area.bottom - area.top,
      ink: style.getPropertyValue("--island-ink-rgb").trim() || "241, 240, 246",
      fill: style.getPropertyValue("--island-background-color").trim() || "#000",
    });
  }, [open]);

  const hasGroups = Boolean(visibleGroups);

  useEffect(() => {
    if (!open || !place || !focusOnOpenRef.current) return;
    focusOnOpenRef.current = false;
    const firstChecked = !hasGroups
      ? menuRef.current?.querySelector<HTMLButtonElement>("[role='menuitemradio'][aria-checked='true']:not(:disabled)")
      : null;
    const target = firstChecked ?? menuRef.current?.querySelector<HTMLButtonElement>(MENU_ITEM_SELECTOR);
    target?.focus({ preventScroll: true });
  }, [open, place, hasGroups]);

  useEffect(() => {
    if (!open) return;
    const hide = () => setMenuOpen(false);
    const close = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && (menuRef.current?.contains(target) || buttonRef.current?.contains(target))) return;
      setMenuOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        setMenuOpen(false);
        buttonRef.current?.focus({ preventScroll: true });
        return;
      }
      if (event.key === "Tab") {
        const target = event.target;
        if (target instanceof Node && menuRef.current?.contains(target)) {
          event.preventDefault();
          setMenuOpen(false);
          buttonRef.current?.focus({ preventScroll: true });
        }
        return;
      }
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      const target = event.target;
      if (!(target instanceof Node) || (!menuRef.current?.contains(target) && !buttonRef.current?.contains(target))) return;
      const enabled = [...(menuRef.current?.querySelectorAll<HTMLButtonElement>(MENU_ITEM_SELECTOR) ?? [])];
      if (enabled.length === 0) return;
      const at = enabled.indexOf(document.activeElement as HTMLButtonElement);
      const next =
        event.key === "ArrowDown" ? (at + 1) % enabled.length
        : event.key === "ArrowUp" ? (at <= 0 ? enabled.length - 1 : at - 1)
        : event.key === "Home" ? 0
        : event.key === "End" ? enabled.length - 1
        : null;
      if (next === null) return;
      event.preventDefault();
      event.stopPropagation();
      const item = enabled[next];
      item.focus({ preventScroll: true });
      const menu = menuRef.current;
      if (menu) {
        const itemTop = item.offsetTop;
        const itemBottom = itemTop + item.offsetHeight;
        if (itemTop < menu.scrollTop) menu.scrollTop = itemTop;
        else if (itemBottom > menu.scrollTop + menu.clientHeight) menu.scrollTop = itemBottom - menu.clientHeight;
      }
    };
    document.addEventListener("pointerdown", close, true);
    document.addEventListener("scroll", close, true);
    window.addEventListener("blur", hide);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("pointerdown", close, true);
      document.removeEventListener("scroll", close, true);
      window.removeEventListener("blur", hide);
      document.removeEventListener("keydown", onKey, true);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const renderItem = (item: RowMenuItem, groupSelection?: RowMenuSelection, groupKeepOpen?: boolean, showCheckSlot = false) => {
    const role = resolveRole(item, groupSelection);
    const selectable = role !== "menuitem";
    const selected = Boolean(item.selected);
    const stayOpen = item.keepOpen ?? groupKeepOpen ?? keepOpen;
    return (
      <button
        key={item.key}
        className={`row-menu__item${item.danger ? " row-menu__item--danger" : ""}${selected ? " row-menu__item--selected" : ""}`}
        type="button"
        role={role}
        aria-checked={selectable ? selected : undefined}
        disabled={item.disabled}
        data-confirm-control={item.confirming ? "true" : undefined}
        data-menu-item={item.dataMenuItem}
        onClick={(event) => {
          item.onSelect();
          if (!stayOpen) {
            const shouldRestoreFocus = event.detail === 0 && menuRef.current?.contains(document.activeElement);
            setMenuOpen(false);
            if (shouldRestoreFocus) buttonRef.current?.focus({ preventScroll: true });
          }
        }}
      >
        {showCheckSlot && (
          <span className="row-menu__check" aria-hidden="true">
            {selected && <Check size={13} strokeWidth={2.4} />}
          </span>
        )}
        {item.icon}
        <span>{item.label}</span>
      </button>
    );
  };

  const flatHasCheckSlot = Boolean(items?.some((item) => resolveRole(item, selection) !== "menuitem"));
  const isViewPill = Boolean(buttonClassName?.includes("island-view-pill"));

  return (
    <>
      <button
        ref={(node) => {
          buttonRef.current = node;
          if (triggerRef) triggerRef.current = node;
        }}
        className={children ? buttonClassName : `island-list-icon-button${open ? " island-list-icon-button--open" : ""}`}
        type="button"
        data-window-drag={isViewPill ? "false" : undefined}
        aria-label={label}
        title={tooltip ? label : undefined}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={(event) => {
          event.stopPropagation();
          setMenuOpen(!open, event.detail === 0);
        }}
        onKeyDown={(event) => {
          if (!open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
            event.preventDefault();
            event.stopPropagation();
            setMenuOpen(true, true);
          }
        }}
      >
        {children ?? <MoreHorizontal size={15} strokeWidth={2.2} aria-hidden="true" />}
      </button>
      {open && createPortal(
        <div
          ref={menuRef}
          className={groups ? "row-menu row-menu--grouped" : "row-menu"}
          role="menu"
          aria-label={label}
          style={{ left: place?.left ?? -9999, top: place?.top ?? -9999, maxHeight: place?.maxHeight, width: MENU_WIDTH, "--row-menu-ink": place?.ink, "--row-menu-fill": place?.fill } as CSSProperties}
          onClick={(event) => event.stopPropagation()}
        >
          {visibleGroups
            ? visibleGroups.map((group, index) => {
                const headingId = group.label ? `${menuId}-${group.key}` : undefined;
                const groupSelection = group.selection ?? selection;
                const hasCheckSlot = group.items.some((item) => resolveRole(item, groupSelection) !== "menuitem");
                return (
                  <Fragment key={group.key}>
                    {index > 0 && <div className="row-menu__separator" role="separator" />}
                    <div className="row-menu__group" role="group" aria-labelledby={headingId}>
                      {group.label && (
                        <div id={headingId} className="row-menu__group-label" role="presentation">
                          {group.label}
                        </div>
                      )}
                      {group.items.map((item) => renderItem(item, groupSelection, group.keepOpen, hasCheckSlot))}
                    </div>
                  </Fragment>
                );
              })
            : items?.map((item) => renderItem(item, selection, undefined, flatHasCheckSlot))}
          {footer}
        </div>,
        document.body,
      )}
    </>
  );
}
