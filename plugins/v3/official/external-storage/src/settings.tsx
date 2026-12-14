import type { Context } from "@fuyu/plugin-base";
import { SegmentedControl, Select, Switch } from "fuyu-plugin/ui";
import { useSyncExternalStore, type ReactNode } from "react";
import { SNOOZE_CHOICES, SORT_CHOICES, type ExternalStorageConfig, type SortBy } from "./config.ts";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { bindStoragePresence } from "./presence.ts";
import { textFor } from "./text.ts";
import { useStorage } from "./useStorage.ts";
import "./settings.css";

function Group({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="fuyu-ext-set__group">
      <h3 className="fuyu-ext-set__title">{title}</h3>
      {hint && <p className="fuyu-ext-set__hint">{hint}</p>}
      {children}
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="fuyu-ext-set__row">
      <span className="fuyu-ext-set__label">{label}</span>
      <div className="fuyu-ext-set__control">{children}</div>
    </div>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  bindStoragePresence(ctx);

  function ExternalStorageSection() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error, saveConfig } = useStorage(ctx);
    const { config } = state;
    const copy = textFor();
    const patch = (next: Partial<ExternalStorageConfig>) => saveConfig(next);

    return (
      <section className="fuyu-ext-set">
        <Group title={copy.promptSection} hint={copy.promptHint}>
          <Switch
            className="fuyu-ext-set__switch"
            label={copy.promptOnInsert}
            checked={config.promptOnInsert}
            onChange={(promptOnInsert) => patch({ promptOnInsert })}
          />
          {config.promptOnInsert && (
            <Row label={copy.snoozeLabel}>
              <Select
                ariaLabel={copy.snoozeLabel}
                value={String(config.snoozeMinutes)}
                options={SNOOZE_CHOICES.map((n) => ({ value: String(n), label: copy.snoozeCaption(n) }))}
                onChange={(value) => patch({ snoozeMinutes: Number(value) })}
              />
            </Row>
          )}
        </Group>

        <Group title={copy.browseSection}>
          <Row label={copy.sortLabel}>
            <SegmentedControl
              ariaLabel={copy.sortLabel}
              value={config.sortBy}
              options={SORT_CHOICES.map((value) => ({ value, label: copy.sortNames[value] }))}
              onChange={(value) => patch({ sortBy: value as SortBy })}
            />
          </Row>
          <Switch
            className="fuyu-ext-set__switch"
            label={copy.showHidden}
            checked={config.showHidden}
            onChange={(showHidden) => patch({ showHidden })}
          />
          <Switch
            className="fuyu-ext-set__switch"
            label={copy.confirmDeleteSetting}
            checked={config.confirmDelete}
            onChange={(confirmDelete) => patch({ confirmDelete })}
          />
        </Group>

        <Group title={copy.barSection}>
          <Switch
            className="fuyu-ext-set__switch"
            label={copy.showOnBar}
            checked={config.showOnBar}
            onChange={(showOnBar) => patch({ showOnBar })}
          />
        </Group>
        {error && <p role="alert" className="fuyu-ext-set__hint is-error">{error}</p>}
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", {
    id: "@fuyu/external-storage",
    category: "pluginsV3",
    component: ExternalStorageSection,
  });
}
