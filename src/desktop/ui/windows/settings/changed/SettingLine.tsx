import { useId, type ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { currentText, type SettingField } from "./field";
import "./SettingLine.css";

export function SettingLine({ title, detail, field, note, settings, action, onChange, onLocate }: {
  title: string;
  detail?: string;
  field?: SettingField;
  note?: string;
  settings: IslandSettings;
  action?: ReactNode;
  onChange: (patch: Partial<IslandSettings>) => void;
  onLocate: () => void;
}) {
  const s = useTranslation().settings;
  const id = useId();
  const toggle = note === undefined && field?.toggle === true;
  const value = note ?? (field && !toggle ? currentText(field, settings, s) : null);
  return (
    <div className="setting-line" data-field={field?.key}>
      <div className="setting-line__text">
        {toggle ? <label className="setting-line__title" htmlFor={id}>{title}</label> : <span className="setting-line__title">{title}</span>}
        {detail ? <span className="setting-line__detail">{detail}</span> : null}
      </div>
      <div className="setting-line__side">
        {toggle ? <SettingsSwitch id={id} checked={Boolean(settings[field.key])} onChange={(next) => onChange({ [field.key]: next })} /> : null}
        {value ? <span className="setting-line__value">{value}</span> : null}
        {action}
        <button className="setting-line__locate" type="button" aria-label={s.changed.locateOf(title)} onClick={onLocate}>
          {s.changed.locate}
          <ChevronRight size={13} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}
