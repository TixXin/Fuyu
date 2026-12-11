import { useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { draftOf, enumLabel, fieldKind, parseNumberDraft, type SchemaField, type SchemaJson } from "./schemaFields";

type Props = {
  id: string;
  field: SchemaField;
  value: SchemaJson | undefined;
  disabled: boolean;
  locale: string;
  label?: string;
  onCommit: (value: SchemaJson) => void;
};

export function SchemaScalarControl({ id, field, value, disabled, locale, label, onCommit }: Props) {
  const kind = fieldKind(field);
  const [draft, setDraft] = useState(() => draftOf(value));
  const [base, setBase] = useState(value);
  if (!Object.is(base, value)) {
    setBase(value);
    setDraft(draftOf(value));
  }

  const commitText = () => {
    if (draft !== draftOf(value)) onCommit(draft);
  };
  const commitNumber = () => {
    if (draft.trim() === "") {
      setDraft(draftOf(value));
      return;
    }
    const parsed = parseNumberDraft(draft);
    if (parsed === null) onCommit(draft);
    else if (parsed !== value) onCommit(parsed);
  };
  const onEnter = (commit: () => void) => (event: ReactKeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    event.stopPropagation();
    commit();
  };

  if (kind === "boolean") return <SettingsSwitch id={id} checked={Boolean(value)} disabled={disabled} ariaLabel={label} onChange={(checked) => onCommit(checked)} />;
  if (kind === "select") {
    const options = field.enum ?? [];
    return (
      <select
        id={id}
        className="plugin-panel__schema-select"
        aria-label={label}
        value={draftOf(value)}
        disabled={disabled}
        onChange={(event) => {
          const raw = event.currentTarget.value;
          const matched = options.find((item) => String(item) === raw);
          onCommit(matched !== undefined ? matched : raw);
        }}
      >
        {options.map((option) => (
          <option key={String(option)} value={String(option)}>
            {enumLabel(field, option, locale)}
          </option>
        ))}
      </select>
    );
  }
  if (kind === "number") {
    return (
      <input
        id={id}
        className="plugin-panel__schema-input"
        aria-label={label}
        type="number"
        min={field.minimum}
        max={field.maximum}
        step={field.type === "integer" ? 1 : "any"}
        value={draft}
        disabled={disabled}
        onChange={(event) => setDraft(event.currentTarget.value)}
        onBlur={commitNumber}
        onKeyDown={onEnter(commitNumber)}
      />
    );
  }
  if (kind === "multiline") {
    return (
      <textarea
        id={id}
        className="plugin-panel__schema-input plugin-schema__textarea"
        aria-label={label}
        rows={3}
        value={draft}
        disabled={disabled}
        onChange={(event) => setDraft(event.currentTarget.value)}
        onBlur={commitText}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
          event.preventDefault();
          commitText();
        }}
      />
    );
  }
  return (
    <input
      id={id}
      className="plugin-panel__schema-input"
      aria-label={label}
      type="text"
      value={draft}
      disabled={disabled}
      onChange={(event) => setDraft(event.currentTarget.value)}
      onBlur={commitText}
      onKeyDown={onEnter(commitText)}
    />
  );
}
