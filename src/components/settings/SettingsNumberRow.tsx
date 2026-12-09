import { useEffect, useId, useState, type ReactNode } from "react";
import { SettingsInput } from "./SettingsInput";
import { SettingsRow } from "./SettingsRow";

export function SettingsNumberRow({
  title,
  hint,
  description,
  value,
  min,
  max,
  unit,
  indent,
  since,
  onChange,
}: {
  title: ReactNode;
  hint?: ReactNode;
  description?: ReactNode;
  value: number;
  min: number;
  max: number;
  unit?: string;
  indent?: boolean;
  since?: string;
  onChange: (value: number) => void;
}) {
  const id = useId();
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);

  const commit = () => {
    const number = Math.round(Number(draft));
    const next = Number.isFinite(number) && draft.trim() !== "" ? Math.min(max, Math.max(min, number)) : value;
    setDraft(String(next));
    if (next !== value) onChange(next);
  };

  return (
    <SettingsRow
      title={title}
      hint={hint}
      description={description}
      indent={indent}
      since={since}
      labelFor={id}
      control={
        <>
          <SettingsInput
            id={id}
            className="settings-input--number"
            type="number"
            inputMode="numeric"
            min={min}
            max={max}
            value={draft}
            onChange={(event) => setDraft(event.currentTarget.value)}
            onBlur={commit}
            onKeyDown={(event) => {
              if (event.key === "Enter") commit();
            }}
          />
          {unit ? <span className="settings-number__unit">{unit}</span> : null}
        </>
      }
    />
  );
}
