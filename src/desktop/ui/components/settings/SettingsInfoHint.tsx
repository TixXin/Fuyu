import { useCallback, useContext, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Info } from "lucide-react";
import { useTranslation } from "../../i18n";
import { isImeKey } from "../../lib/imeKey";
import { SettingsDisabledContext } from "./SettingsGroup";
import "./SettingsInfoHint.css";

const OPEN_DELAY_MS = 160;
const CLOSE_DELAY_MS = 120;
const VIEWPORT_MARGIN = 12;
const POPOVER_OFFSET = 8;

export function SettingsInfoHint({ content, label }: { content: ReactNode; label?: string }) {
  const common = useTranslation().common;
  const areaDisabled = useContext(SettingsDisabledContext);
  const tipId = useId();
  const [open, setOpen] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const openTimerRef = useRef<number | undefined>(undefined);
  const closeTimerRef = useRef<number | undefined>(undefined);
  const pinnedRef = useRef(false);

  useEffect(() => {
    pinnedRef.current = pinned;
  }, [pinned]);

  const clearTimers = useCallback(() => {
    window.clearTimeout(openTimerRef.current);
    window.clearTimeout(closeTimerRef.current);
  }, []);

  const closeNow = useCallback(() => {
    clearTimers();
    pinnedRef.current = false;
    setPinned(false);
    setOpen(false);
  }, [clearTimers]);

  const scheduleOpen = useCallback(() => {
    if (areaDisabled) return;
    window.clearTimeout(closeTimerRef.current);
    if (open) return;
    window.clearTimeout(openTimerRef.current);
    openTimerRef.current = window.setTimeout(() => {
      setOpen(true);
    }, OPEN_DELAY_MS);
  }, [areaDisabled, open]);

  const scheduleClose = useCallback(() => {
    window.clearTimeout(openTimerRef.current);
    if (pinnedRef.current) return;
    window.clearTimeout(closeTimerRef.current);
    closeTimerRef.current = window.setTimeout(() => {
      if (!pinnedRef.current) setOpen(false);
    }, CLOSE_DELAY_MS);
  }, []);

  useEffect(() => {
    if (areaDisabled) closeNow();
  }, [areaDisabled, closeNow]);

  useEffect(() => () => clearTimers(), [clearTimers]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || isImeKey(event)) return;
      event.preventDefault();
      closeNow();
    };
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Node)) return;
      if (triggerRef.current?.contains(target) || popoverRef.current?.contains(target)) return;
      closeNow();
    };
    const onScroll = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && popoverRef.current?.contains(target)) return;
      closeNow();
    };
    const onBlur = () => closeNow();
    document.addEventListener("keydown", onKeyDown);
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("scroll", onScroll, true);
    window.addEventListener("blur", onBlur);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("blur", onBlur);
    };
  }, [open, closeNow]);

  useLayoutEffect(() => {
    if (!open) {
      setPlace(null);
      return;
    }
    const measure = () => {
      const trigger = triggerRef.current;
      const popover = popoverRef.current;
      if (!trigger || !popover) return;
      const rect = trigger.getBoundingClientRect();
      const pop = popover.getBoundingClientRect();
      const maxLeft = Math.max(VIEWPORT_MARGIN, window.innerWidth - pop.width - VIEWPORT_MARGIN);
      const left = Math.min(maxLeft, Math.max(VIEWPORT_MARGIN, rect.left + rect.width / 2 - pop.width / 2));
      const above = rect.top - POPOVER_OFFSET - pop.height;
      const below = rect.bottom + POPOVER_OFFSET;
      const maxTop = Math.max(VIEWPORT_MARGIN, window.innerHeight - pop.height - VIEWPORT_MARGIN);
      const top = above >= VIEWPORT_MARGIN ? above : Math.min(maxTop, below);
      setPlace((previous) => (previous?.left === left && previous.top === top ? previous : { left, top }));
    };
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [open, content]);

  const portalHost = triggerRef.current?.closest(".settings-stage, .stage, .island-light") ?? document.body;

  return (
    <span className="settings-info-hint">
      <button
        ref={triggerRef}
        type="button"
        className={open ? "settings-info-hint__trigger settings-info-hint__trigger--open" : "settings-info-hint__trigger"}
        disabled={areaDisabled}
        data-tooltip=""
        aria-label={label ?? common.moreInfo}
        aria-expanded={open}
        aria-describedby={open ? tipId : undefined}
        onPointerEnter={scheduleOpen}
        onPointerLeave={scheduleClose}
        onFocus={(event) => {
          if (event.currentTarget.matches(":focus-visible")) {
            clearTimers();
            setOpen(true);
          }
        }}
        onBlur={(event) => {
          const next = event.relatedTarget;
          if (next instanceof Node && popoverRef.current?.contains(next)) return;
          if (!pinnedRef.current) {
            clearTimers();
            setOpen(false);
          }
        }}
        onClick={(event) => {
          event.preventDefault();
          event.stopPropagation();
          clearTimers();
          if (open && pinned) {
            pinnedRef.current = false;
            setPinned(false);
            setOpen(false);
          } else {
            pinnedRef.current = true;
            setPinned(true);
            setOpen(true);
          }
        }}
      >
        <Info size={13} strokeWidth={2} aria-hidden="true" />
      </button>
      {open
        ? createPortal(
            <div
              ref={popoverRef}
              id={tipId}
              className="settings-info-hint__popover"
              role="tooltip"
              style={{ top: place?.top ?? 0, left: place?.left ?? 0, visibility: place ? undefined : "hidden" }}
              onPointerEnter={() => window.clearTimeout(closeTimerRef.current)}
              onPointerLeave={scheduleClose}
            >
              {content}
            </div>,
            portalHost,
          )
        : null}
    </span>
  );
}
