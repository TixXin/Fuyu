import { useRef } from "react";
import { Braces } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { insertAt, type VariableChoice } from "./draft.ts";

export function TemplateInput({
  id,
  value,
  variables,
  multiline = false,
  monospace = false,
  readOnly = false,
  invalid = false,
  placeholder,
  onChange,
  tokenOf,
}: {
  id: string;
  value: string;
  variables: readonly VariableChoice[];
  multiline?: boolean;
  monospace?: boolean;
  readOnly?: boolean;
  invalid?: boolean;
  placeholder?: string;
  onChange: (value: string) => void;
  tokenOf: (choice: VariableChoice) => string;
}) {
  const t = useTranslation().settings.actions;
  const field = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const label = (choice: VariableChoice) => {
    switch (choice.kind) {
      case "param": return t.variables.param(choice.name);
      case "step": return t.variables.step(choice.index + 1, choice.name);
      default: return t.variables[choice.kind];
    }
  };

  const insert = (position: string) => {
    const choice = variables[Number(position)];
    if (!choice) return;
    const element = field.current;
    const next = insertAt(value, tokenOf(choice), element?.selectionStart ?? null, element?.selectionEnd ?? null);
    onChange(next.text);
    window.requestAnimationFrame(() => {
      element?.focus();
      element?.setSelectionRange(next.caret, next.caret);
    });
  };

  const className = ["settings-input", "actions-field__input", monospace ? "settings-input--mono" : "", multiline ? "actions-field__input--area" : ""].filter(Boolean).join(" ");
  const shared = {
    id,
    ref: field,
    className,
    value,
    placeholder,
    readOnly,
    spellCheck: false,
    "aria-invalid": invalid || undefined,
    onChange: (event: { target: { value: string } }) => onChange(event.target.value),
  };

  return (
    <div className="actions-template-input">
      {multiline ? <textarea rows={3} {...shared} /> : <input {...shared} />}
      {readOnly || variables.length === 0 ? null : (
        <label className="actions-variable" title={t.insertVariable}>
          <Braces size={13} strokeWidth={2.1} aria-hidden="true" />
          <select className="actions-variable__select" aria-label={t.insertVariable} value="" onChange={(event) => insert(event.target.value)}>
            <option value="" disabled>
              {t.insertVariable}
            </option>
            {variables.map((choice, position) => (
              <option key={position} value={position}>
                {label(choice)}
              </option>
            ))}
          </select>
        </label>
      )}
    </div>
  );
}
