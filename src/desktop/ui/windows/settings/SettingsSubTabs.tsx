import { useRef } from "react";
import { useTranslation } from "../../i18n";
import type { SettingsCategory } from "./categories";
import "./SettingsSubTabs.css";

export function SettingsSubTabs({ tabs, active, label, unread, onChange }: {
  tabs: readonly { id: SettingsCategory; label: string }[];
  active: SettingsCategory;
  label: string;
  unread?: ReadonlySet<SettingsCategory>;
  onChange: (page: SettingsCategory) => void;
}) {
  const badge = useTranslation().settings.categories.whatsNew.badge;
  const bar = useRef<HTMLDivElement>(null);
  const move = (index: number) => {
    const next = tabs[(index + tabs.length) % tabs.length].id;
    onChange(next);
    requestAnimationFrame(() => bar.current?.querySelector<HTMLButtonElement>(`[data-subtab='${next}']`)?.focus());
  };
  return (
    <div className="settings-subtabs" data-tauri-drag-region>
      <div ref={bar} className="settings-subtabs__track" role="tablist" aria-label={label}>
        {tabs.map(({ id, label: name }, index) => (
          <button
            key={id}
            className={`settings-subtabs__tab${id === active ? " settings-subtabs__tab--active" : ""}`}
            type="button"
            role="tab"
            aria-selected={id === active}
            tabIndex={id === active ? 0 : -1}
            data-subtab={id}
            onClick={() => onChange(id)}
            onKeyDown={(event) => {
              const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
              if (step === 0) return;
              event.preventDefault();
              move(index + step);
            }}
          >
            {name}
            {unread?.has(id) ? <span className="settings-tabs__new">{badge}</span> : null}
          </button>
        ))}
      </div>
    </div>
  );
}
