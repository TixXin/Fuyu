import { useEffect, useRef, useState } from "react";
import { Coffee } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { useIslandOverlayDismiss } from "../../../lib/island-overlay/dismissOverlays";
import type { KeepAwakeSnapshot } from "./api";
import {
  keepAwakeStatusText,
  selectedManualOption,
  type KeepAwakeManualOption,
} from "./model";
import "./AgentKeepAwakeButton.css";

const MANUAL_OPTIONS: readonly KeepAwakeManualOption[] = ["off", "30", "60", "120", "indefinite"];

export function AgentKeepAwakeButton({
  snapshot,
  now,
  autoEnabled,
  keepDisplay,
  onManualChange,
  onToggleAuto,
  onToggleDisplay,
}: {
  snapshot: KeepAwakeSnapshot;
  now: number;
  autoEnabled: boolean;
  keepDisplay: boolean;
  onManualChange: (option: KeepAwakeManualOption) => void;
  onToggleAuto: (next: boolean) => void;
  onToggleDisplay: (next: boolean) => void;
}) {
  const text = useTranslation().agent.sessions.keepAwake;
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useIslandOverlayDismiss(open, () => setOpen(false));

  useEffect(() => {
    if (!open) return;
    const closeOutside = (event: PointerEvent) => {
      if (!ref.current?.contains(event.target as Node)) setOpen(false);
    };
    const closeOnEscape = (event: KeyboardEvent) => event.key === "Escape" && setOpen(false);
    const close = () => setOpen(false);
    window.addEventListener("pointerdown", closeOutside);
    window.addEventListener("keydown", closeOnEscape);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", closeOutside);
      window.removeEventListener("keydown", closeOnEscape);
      window.removeEventListener("blur", close);
    };
  }, [open]);

  const statusText = keepAwakeStatusText(snapshot, now, text.status);
  const selected = selectedManualOption(snapshot, now);
  const buttonLabel = snapshot.active ? `${text.label} · ${statusText}` : text.label;

  return (
    <div className="agent-keep-awake" ref={ref} data-window-drag="false">
      <button
        className={`icon-button${snapshot.active ? " agent-keep-awake__button--active" : ""}${open ? " agent-keep-awake__button--open" : ""}`}
        type="button"
        aria-label={buttonLabel}
        title={buttonLabel}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-pressed={snapshot.active}
        onClick={(event) => {
          event.stopPropagation();
          setOpen(!open);
        }}
      >
        <Coffee size={16} strokeWidth={1.6} absoluteStrokeWidth aria-hidden="true" />
      </button>
      {open && (
        <div className="agent-keep-awake__menu" role="dialog" aria-label={text.label}>
          <div className="agent-keep-awake__status" role="status">
            <span className={`agent-keep-awake__dot${snapshot.active ? " agent-keep-awake__dot--on" : ""}`} aria-hidden="true" />
            <span className="agent-keep-awake__status-text">{statusText}</span>
          </div>
          <div className="agent-keep-awake__row" role="radiogroup" aria-label={text.manualLabel}>
            {MANUAL_OPTIONS.map((option) => (
              <button
                key={option}
                type="button"
                role="radio"
                aria-checked={selected === option}
                className={`agent-keep-awake__option${selected === option ? " agent-keep-awake__option--on" : ""}`}
                onClick={() => onManualChange(option)}
              >
                {text.presets[option]}
              </button>
            ))}
          </div>
          <div className="agent-keep-awake__toggles">
            <button
              type="button"
              role="switch"
              aria-checked={autoEnabled}
              className="agent-keep-awake__toggle"
              onClick={() => onToggleAuto(!autoEnabled)}
            >
              <span>{text.autoLabel}</span>
              <span className={`agent-keep-awake__pill${autoEnabled ? " agent-keep-awake__pill--on" : ""}`}>{autoEnabled ? text.on : text.off}</span>
            </button>
            <button
              type="button"
              role="switch"
              aria-checked={keepDisplay}
              className="agent-keep-awake__toggle"
              onClick={() => onToggleDisplay(!keepDisplay)}
            >
              <span>{text.displayLabel}</span>
              <span className={`agent-keep-awake__pill${keepDisplay ? " agent-keep-awake__pill--on" : ""}`}>{keepDisplay ? text.on : text.off}</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
