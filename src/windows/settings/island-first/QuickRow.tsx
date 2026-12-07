import { useId, type ReactNode } from "react";
import { useTranslation } from "../../../i18n";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import type { IslandSettings } from "../../../lib/settings/types";
import { quickPatch, quickValue, type QuickItem } from "./quickSettings";

export function QuickRow({ item, settings, onChange }: { item: QuickItem; settings: IslandSettings; onChange: (patch: Partial<IslandSettings>) => void }) {
  const id = useId();
  const t = useTranslation().settings;
  const title = item.title(t);
  const value = quickValue(item, settings);
  const set = (next: string | boolean) => onChange(quickPatch(item, next));
  let control: ReactNode;
  if (item.kind === "toggle") {
    control = <SettingsSwitch id={id} checked={Boolean(value)} onChange={set} />;
  } else {
    control = <SettingsChoice value={String(value)} ariaLabel={title} options={item.options.map((option) => ({ value: option.value, label: option.label(t) }))} onChange={set} />;
  }
  return (
    <SettingsRow
      className="isf-quick"
      searchable={false}
      title={title}
      labelFor={item.kind === "toggle" ? id : undefined}
      description={item.hint?.(t)}
      control={control}
    />
  );
}
