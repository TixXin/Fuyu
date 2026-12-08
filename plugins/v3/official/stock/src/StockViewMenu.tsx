import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { CheckIcon, ChevronDownIcon, LayoutIcon } from "./icons.tsx";
import {
  DEFAULT_SETTINGS,
  LAYOUT_OPTIONS,
  type ColorScheme,
  type LayoutMode,
  type StockSettings,
} from "./model.ts";
import { text } from "./text.ts";
import "./viewMenu.css";

const DISMISS_OVERLAYS_EVENT = "fuyu-dismiss-island-overlays";

export interface StockViewMenuProps {
  layout: LayoutMode;
  colorScheme: ColorScheme;
  onChange: (patch: Partial<Pick<StockSettings, "layout" | "colorScheme">>) => void;
}

const COLOR_SCHEMES: readonly ColorScheme[] = ["redUp", "greenUp"];

export function StockViewMenu({ layout, colorScheme, onChange }: StockViewMenuProps) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const focusIntentRef = useRef<"selected" | "first" | "last" | null>(null);
  const menuId = useId();
  const layoutGroupId = useId();
  const colorGroupId = useId();

  const close = useCallback((restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      triggerRef.current?.focus();
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (target instanceof Node && wrapRef.current?.contains(target)) return;
      close(false);
    };
    const onDismiss = () => close(false);
    const onBlur = () => close(false);
    // eslint-disable-next-line fuyu/no-unmanaged-listener -- window part cleans up menu dismiss listeners in the effect cleanup
    document.addEventListener("pointerdown", onPointerDown, true);
    // eslint-disable-next-line fuyu/no-unmanaged-listener -- window part cleans up menu dismiss listeners in the effect cleanup
    window.addEventListener(DISMISS_OVERLAYS_EVENT, onDismiss);
    // eslint-disable-next-line fuyu/no-unmanaged-listener -- window part cleans up menu dismiss listeners in the effect cleanup
    window.addEventListener("blur", onBlur);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener(DISMISS_OVERLAYS_EVENT, onDismiss);
      window.removeEventListener("blur", onBlur);
    };
  }, [open, close]);

  useEffect(() => {
    if (!open) return;
    const intent = focusIntentRef.current;
    focusIntentRef.current = null;
    if (!intent) return;
    const items = menuRef.current ? [...menuRef.current.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]')] : [];
    if (items.length === 0) return;
    if (intent === "last") {
      items[items.length - 1]?.focus();
      return;
    }
    if (intent === "selected") {
      const active = items.find((item) => item.getAttribute("aria-checked") === "true");
      (active ?? items[0])?.focus();
      return;
    }
    items[0]?.focus();
  }, [open]);

  const handleTriggerKeyDown = (event: ReactKeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      focusIntentRef.current = "selected";
      setOpen(true);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      focusIntentRef.current = "last";
      setOpen(true);
    } else if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      close(true);
    }
  };

  const handleMenuKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close(true);
      return;
    }
    if (event.key === "Tab") {
      close(false);
      return;
    }
    const items = menuRef.current ? [...menuRef.current.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]')] : [];
    if (items.length === 0) return;
    const currentIndex = items.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "ArrowDown") {
      event.preventDefault();
      items[(currentIndex + 1 + items.length) % items.length]?.focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      items[(currentIndex - 1 + items.length) % items.length]?.focus();
    } else if (event.key === "Home") {
      event.preventDefault();
      items[0]?.focus();
    } else if (event.key === "End") {
      event.preventDefault();
      items[items.length - 1]?.focus();
    }
  };

  const currentLabel = text.layouts[layout];
  const colorLabel = colorScheme === "greenUp" ? text.greenUp : text.redUp;
  const summary = `${text.viewMenuTitle} · ${currentLabel} · ${colorLabel}`;
  const isModified = layout !== DEFAULT_SETTINGS.layout || colorScheme !== DEFAULT_SETTINGS.colorScheme;

  return (
    <div ref={wrapRef} className="fuyu-stock__view-wrap">
      <button
        ref={triggerRef}
        type="button"
        data-window-drag="false"
        className={open ? "fuyu-stock__view-pill is-open" : "fuyu-stock__view-pill"}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={summary}
        data-tooltip={summary}
        onClick={() => setOpen((prev) => !prev)}
        onKeyDown={handleTriggerKeyDown}
      >
        <LayoutIcon size={12} />
        <span className="fuyu-stock__view-pill-label">{currentLabel}</span>
        {isModified && <span className="fuyu-stock__view-pill-dot" aria-hidden="true" />}
        <span className="fuyu-stock__view-pill-caret" aria-hidden="true">
          <ChevronDownIcon size={12} />
        </span>
      </button>
      {open && (
        <div
          ref={menuRef}
          id={menuId}
          role="menu"
          aria-label={text.viewMenuTitle}
          className="fuyu-stock__view-menu"
          onKeyDown={handleMenuKeyDown}
        >
          <div role="group" aria-labelledby={layoutGroupId} className="fuyu-stock__view-group">
            <div id={layoutGroupId} className="fuyu-stock__view-heading">
              {text.viewLayoutGroup}
            </div>
            {LAYOUT_OPTIONS.map((option) => {
              const checked = layout === option;
              return (
                <button
                  key={option}
                  type="button"
                  role="menuitemradio"
                  aria-checked={checked}
                  className={checked ? "fuyu-stock__view-item is-selected" : "fuyu-stock__view-item"}
                  onClick={() => onChange({ layout: option })}
                >
                  <span className="fuyu-stock__view-check" aria-hidden="true">
                    {checked ? <CheckIcon size={12} /> : null}
                  </span>
                  <span className="fuyu-stock__view-item-label">{text.layouts[option]}</span>
                </button>
              );
            })}
          </div>
          <div className="fuyu-stock__view-sep" role="separator" />
          <div role="group" aria-labelledby={colorGroupId} className="fuyu-stock__view-group">
            <div id={colorGroupId} className="fuyu-stock__view-heading">
              {text.viewColorGroup}
            </div>
            {COLOR_SCHEMES.map((scheme) => {
              const checked = colorScheme === scheme;
              const label = scheme === "greenUp" ? text.greenUp : text.redUp;
              return (
                <button
                  key={scheme}
                  type="button"
                  role="menuitemradio"
                  aria-checked={checked}
                  className={checked ? "fuyu-stock__view-item is-selected" : "fuyu-stock__view-item"}
                  onClick={() => onChange({ colorScheme: scheme })}
                >
                  <span className="fuyu-stock__view-check" aria-hidden="true">
                    {checked ? <CheckIcon size={12} /> : null}
                  </span>
                  <span className="fuyu-stock__view-item-label">{label}</span>
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
