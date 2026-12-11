import { useState } from "react";
import type { SchemaFormCopy } from "./SchemaFieldRow";

type Props = {
  id: string;
  saved: boolean;
  disabled: boolean;
  copy: SchemaFormCopy;
  onSave: (value: string | null) => void;
};

export function SchemaSecretControl({ id, saved, disabled, copy, onSave }: Props) {
  const [draft, setDraft] = useState("");
  const save = () => {
    if (!draft) return;
    onSave(draft);
    setDraft("");
  };
  return (
    <div className="plugin-schema__secret">
      <span className={`plugin-schema__secret-state${saved ? " plugin-schema__secret-state--saved" : ""}`}>{saved ? copy.secretSaved : copy.secretUnset}</span>
      <input
        id={id}
        className="plugin-panel__schema-input"
        type="password"
        autoComplete="off"
        spellCheck={false}
        placeholder={copy.secretPlaceholder}
        value={draft}
        disabled={disabled}
        onChange={(event) => setDraft(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter") return;
          event.preventDefault();
          event.stopPropagation();
          save();
        }}
      />
      <button type="button" className="plugin-panel__btn" disabled={disabled || !draft} onClick={save}>
        {copy.secretSave}
      </button>
      {saved ? (
        <button type="button" className="plugin-panel__btn" disabled={disabled} onClick={() => onSave(null)}>
          {copy.clear}
        </button>
      ) : null}
    </div>
  );
}
