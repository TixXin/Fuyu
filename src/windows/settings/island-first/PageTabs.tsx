import { useRef } from "react";
import { useTranslation } from "../../../i18n";
import "../SettingsTabs.css";

export function PageTabs<T extends string>({ tabs, active, label, unread, onChange }: {
  tabs: readonly { id: T; label: string }[];
  active: T;
  label: string;
  unread?: ReadonlySet<string>;
  onChange: (id: T) => void;
}) {
  const badge = useTranslation().settings.categories.whatsNew.badge;
  const bar = useRef<HTMLDivElement>(null);
  if (tabs.length < 2) return null;
  const move = (from: T, step: number) => {
    const index = tabs.findIndex((tab) => tab.id === from);
    const next = tabs[(index + step + tabs.length) % tabs.length].id;
    onChange(next);
    requestAnimationFrame(() => bar.current?.querySelector<HTMLButtonElement>(`[data-tab='${next}']`)?.focus());
  };
  return (
    <div ref={bar} className="settings-tabs isf-tabs" role="tablist" aria-label={label}>
      {tabs.map((tab) => (
        <button
          key={tab.id}
          className={`settings-tabs__tab${tab.id === active ? " settings-tabs__tab--active" : ""}`}
          type="button"
          role="tab"
          data-tab={tab.id}
          aria-selected={tab.id === active}
          tabIndex={tab.id === active ? 0 : -1}
          onClick={() => onChange(tab.id)}
          onKeyDown={(event) => {
            if (event.key === "ArrowRight") move(tab.id, 1);
            if (event.key === "ArrowLeft") move(tab.id, -1);
          }}
        >
          {tab.label}
          {unread?.has(tab.id) ? <span className="settings-tabs__new">{badge}</span> : null}
        </button>
      ))}
    </div>
  );
}
