import { Coffee } from "lucide-react";
import { DisplayPopover, type DisplayPopoverRow, type DisplayPopoverToggle } from "../../../components/list/DisplayPopover";
import { useTranslation } from "../../../i18n";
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
  const statusText = keepAwakeStatusText(snapshot, now, text.status);
  const selected = selectedManualOption(snapshot, now);
  const buttonLabel = snapshot.active ? `${text.label} · ${statusText}` : text.label;

  const rows: DisplayPopoverRow[] = [
    {
      key: "manual",
      title: text.manualLabel,
      hideTitle: true,
      value: selected,
      options: MANUAL_OPTIONS.map((option) => ({ value: option, label: text.presets[option] })),
      onSelect: (next) => onManualChange(next as KeepAwakeManualOption),
    },
  ];

  const toggles: DisplayPopoverToggle[] = [
    {
      key: "auto",
      label: text.autoLabel,
      checked: autoEnabled,
      badge: autoEnabled ? text.on : text.off,
      badgeClassName: "agent-keep-awake__pill",
      badgeOnClassName: "agent-keep-awake__pill--on",
      onToggle: () => onToggleAuto(!autoEnabled),
    },
    {
      key: "display",
      label: text.displayLabel,
      checked: keepDisplay,
      badge: keepDisplay ? text.on : text.off,
      badgeClassName: "agent-keep-awake__pill",
      badgeOnClassName: "agent-keep-awake__pill--on",
      onToggle: () => onToggleDisplay(!keepDisplay),
    },
  ];

  return (
    <DisplayPopover
      label={text.label}
      header={
        <div className="agent-keep-awake__status" role="status">
          <span className={`agent-keep-awake__dot${snapshot.active ? " agent-keep-awake__dot--on" : ""}`} aria-hidden="true" />
          <span className="agent-keep-awake__status-text">{statusText}</span>
        </div>
      }
      rows={rows}
      toggles={toggles}
      className="agent-keep-awake"
      menuClassName="agent-keep-awake__menu"
      rowClassName="agent-keep-awake__row"
      optionClassName="agent-keep-awake__option"
      optionOnClassName="agent-keep-awake__option--on"
      footerClassName="agent-keep-awake__toggles"
      toggleClassName="agent-keep-awake__toggle"
      renderTrigger={({ ref, open, toggle, openWithKeyboard }) => (
        <button
          ref={ref}
          className={`icon-button${snapshot.active ? " agent-keep-awake__button--active" : ""}${open ? " agent-keep-awake__button--open" : ""}`}
          type="button"
          aria-label={buttonLabel}
          title={buttonLabel}
          aria-haspopup="dialog"
          aria-expanded={open}
          aria-pressed={snapshot.active}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.stopPropagation();
            toggle(event.detail === 0);
          }}
          onKeyDown={(event) => {
            if (!open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
              event.preventDefault();
              event.stopPropagation();
              openWithKeyboard();
            }
          }}
        >
          <Coffee size={16} strokeWidth={1.6} absoluteStrokeWidth aria-hidden="true" />
        </button>
      )}
    />
  );
}
