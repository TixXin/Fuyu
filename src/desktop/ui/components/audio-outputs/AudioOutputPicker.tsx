import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { Bluetooth, Check, Headphones, Headset, Monitor, Speaker, Usb, Volume2, type LucideIcon } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import type { AudioOutputKind } from "../../lib/audio-outputs/model.ts";
import { useAudioOutputs } from "../../lib/audio-outputs/useAudioOutputs";
import { useIslandOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import "./AudioOutputPicker.css";

type PickerVariant = "music" | "widget";

type MenuPlace = {
  top: number;
  left: number;
  maxHeight: number;
  width: number;
  ink: string;
  fill: string;
  root: Element;
};

const MENU_WIDTH = 228;
const MENU_OFFSET = 6;
const EDGE_INSET = 8;
const FALLBACK_HEIGHT = 220;

const KIND_ICONS: Record<AudioOutputKind, LucideIcon> = {
  bluetooth: Bluetooth,
  headphones: Headphones,
  headset: Headset,
  speaker: Speaker,
  monitor: Monitor,
  usb: Usb,
  other: Volume2,
};

function OutputKindIcon({ kind, size }: { kind: AudioOutputKind; size: number }) {
  const Icon = KIND_ICONS[kind];
  return <Icon size={size} strokeWidth={2.1} aria-hidden="true" />;
}

function resolvePlace(trigger: HTMLButtonElement, menuHeight: number): MenuPlace {
  const anchor = trigger.getBoundingClientRect();
  const bounds = (
    trigger.closest(".island__surface")
    ?? trigger.closest(".island__expanded")
    ?? trigger.closest(".stage")
    ?? document.documentElement
  ).getBoundingClientRect();
  const areaTop = Math.max(0, bounds.top) + EDGE_INSET;
  const areaBottom = Math.min(window.innerHeight, bounds.bottom || window.innerHeight) - EDGE_INSET;
  const areaLeft = Math.max(0, bounds.left) + EDGE_INSET;
  const areaRight = Math.min(window.innerWidth, bounds.right || window.innerWidth) - EDGE_INSET;
  const width = Math.min(MENU_WIDTH, Math.max(168, Math.floor(areaRight - areaLeft)));
  const height = menuHeight > 0 ? menuHeight : FALLBACK_HEIGHT;
  const below = anchor.bottom + MENU_OFFSET;
  const above = anchor.top - MENU_OFFSET - height;
  const top =
    below + height <= areaBottom
      ? below
      : above >= areaTop
        ? above
        : Math.max(areaTop, areaBottom - height);
  const left = Math.max(areaLeft, Math.min(anchor.right - width, areaRight - width));
  const style = getComputedStyle(trigger);
  return {
    top,
    left,
    width,
    maxHeight: Math.max(96, Math.floor(areaBottom - areaTop)),
    ink: style.getPropertyValue("--island-ink-rgb").trim() || "241, 240, 246",
    fill: style.getPropertyValue("--island-background-color").trim() || "var(--color-surface-0)",
    root: trigger.closest(".island-taskbar-panel") ?? trigger.closest(".stage") ?? document.body,
  };
}

export function AudioOutputPicker({
  variant = "music",
  className,
}: {
  variant?: PickerVariant;
  className?: string;
}) {
  const text = useTranslation().common.audioOutput;
  const formatError = useErrorText();
  const { devices, current, loading, switchingId, error, refresh, select } = useAudioOutputs();
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState<MenuPlace | null>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  const hide = useCallback(() => {
    setOpen(false);
    setPlace(null);
  }, []);

  useIslandOverlayDismiss(open, hide);

  useLayoutEffect(() => {
    if (!open || !triggerRef.current) return;
    setPlace(resolvePlace(triggerRef.current, menuRef.current?.offsetHeight ?? 0));
  }, [open, devices.length, error]);

  useEffect(() => {
    if (!open) return;
    const closeOutside = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && (triggerRef.current?.contains(target) || menuRef.current?.contains(target))) return;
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

  const currentKind: AudioOutputKind = current?.kind ?? "speaker";
  const label = text.buttonLabel(current?.name ?? null);
  const title = current ? `${text.title} · ${current.name}` : text.title;
  const baseTriggerClass =
    variant === "music"
      ? "music-icon-button audio-output-picker__trigger"
      : "audio-output-picker__trigger audio-output-picker__trigger--widget";
  const triggerClassName = [baseTriggerClass, open ? "audio-output-picker__trigger--open" : "", className ?? ""]
    .filter(Boolean)
    .join(" ");

  const toggle = () => {
    if (open) {
      hide();
      return;
    }
    setOpen(true);
    void refresh();
  };

  const handlePick = async (id: string, isDefault: boolean) => {
    if (isDefault) {
      hide();
      return;
    }
    const switched = await select(id);
    if (switched) hide();
  };

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className={triggerClassName}
        aria-label={label}
        title={title}
        aria-haspopup="listbox"
        aria-expanded={open}
        data-device-kind={currentKind}
        data-variant={variant}
        data-window-drag="false"
        onPointerDown={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation();
          toggle();
        }}
      >
        <OutputKindIcon kind={currentKind} size={variant === "music" ? 15 : 13} />
      </button>
      {open && place && createPortal(
        <div
          ref={menuRef}
          className="audio-output-picker__menu"
          role="dialog"
          aria-label={text.title}
          data-window-drag="false"
          style={{
            top: place.top,
            left: place.left,
            width: place.width,
            maxHeight: place.maxHeight,
            "--audio-picker-ink": place.ink,
            "--audio-picker-fill": place.fill,
          } as CSSProperties}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => event.stopPropagation()}
        >
          <div className="audio-output-picker__header">
            <span className="audio-output-picker__title">{text.title}</span>
            {switchingId && <span className="audio-output-picker__status">{text.switching}</span>}
          </div>
          {Boolean(error) && (
            <p className="audio-output-picker__error" role="alert">
              {formatError(error)}
            </p>
          )}
          {devices.length === 0 && !loading ? (
            <p className="audio-output-picker__empty">{text.empty}</p>
          ) : (
            <div className="audio-output-picker__list" role="listbox" aria-label={text.title}>
              {devices.map((device) => {
                const busy = switchingId === device.id;
                return (
                  <button
                    key={device.id}
                    type="button"
                    role="option"
                    aria-selected={device.isDefault}
                    disabled={switchingId !== null}
                    data-device-id={device.id}
                    data-device-kind={device.kind}
                    className={`audio-output-picker__item${device.isDefault ? " audio-output-picker__item--active" : ""}`}
                    title={device.name}
                    onClick={() => void handlePick(device.id, device.isDefault)}
                  >
                    <span className="audio-output-picker__item-icon">
                      <OutputKindIcon kind={device.kind} size={14} />
                    </span>
                    <span className="audio-output-picker__item-body">
                      <span className="audio-output-picker__item-name">{device.name}</span>
                      <span className="audio-output-picker__item-kind">{text.kinds[device.kind]}</span>
                    </span>
                    {device.isDefault && !busy && (
                      <Check className="audio-output-picker__check" size={14} strokeWidth={2.4} aria-hidden="true" />
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>,
        place.root,
      )}
    </>
  );
}
