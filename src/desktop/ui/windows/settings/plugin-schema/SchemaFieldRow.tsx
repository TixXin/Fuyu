import type { Translations } from "../../../i18n";
import { enumLabel, fieldKind, isBlockKind, resolveSchemaText, toggleChoice, type SchemaField, type SchemaJson } from "./schemaFields";
import { SchemaListField } from "./SchemaListField";
import { SchemaObjectFields } from "./SchemaObjectFields";
import { SchemaPathControl } from "./SchemaPathControl";
import { SchemaScalarControl } from "./SchemaScalarControl";
import { SchemaSecretControl } from "./SchemaSecretControl";

export type SchemaFormCopy = Translations["settings"]["pluginHost"]["schemaForm"];

type Props = {
  id: string;
  fieldKey: string;
  field: SchemaField;
  value: SchemaJson | undefined;
  secretSaved: boolean;
  disabled: boolean;
  locale: string;
  copy: SchemaFormCopy;
  onCommit: (value: SchemaJson) => void;
  onSecret: (value: string | null) => void;
};

function SchemaChoices({ id, field, value, disabled, locale, onCommit }: Pick<Props, "id" | "field" | "value" | "disabled" | "locale" | "onCommit">) {
  const options = field.items?.enum ?? [];
  const chosen = Array.isArray(value) ? value : [];
  return (
    <div className="plugin-schema__choices" role="group" aria-labelledby={`${id}-label`}>
      {options.map((option) => (
        <label key={String(option)} className="plugin-schema__choice">
          <input type="checkbox" checked={chosen.includes(option)} disabled={disabled} onChange={(event) => onCommit(toggleChoice(chosen, option, event.currentTarget.checked, options))} />
          <span>{enumLabel(field.items ?? {}, option, locale)}</span>
        </label>
      ))}
    </div>
  );
}

export function SchemaFieldRow({ id, fieldKey, field, value, secretSaved, disabled, locale, copy, onCommit, onSecret }: Props) {
  const kind = fieldKind(field);
  const block = isBlockKind(kind);
  const label = resolveSchemaText(field.title, locale, fieldKey);
  const desc = resolveSchemaText(field.description, locale, "");
  const control =
    kind === "choices" ? (
      <SchemaChoices id={id} field={field} value={value} disabled={disabled} locale={locale} onCommit={onCommit} />
    ) : kind === "list" ? (
      <SchemaListField id={id} field={field} value={value} disabled={disabled} locale={locale} copy={copy} onCommit={onCommit} />
    ) : kind === "object" ? (
      <SchemaObjectFields id={id} field={field} value={value} disabled={disabled} locale={locale} onCommit={onCommit} />
    ) : kind === "file" || kind === "folder" ? (
      <SchemaPathControl id={id} folder={kind === "folder"} value={value} disabled={disabled} title={label} copy={copy} onCommit={onCommit} />
    ) : kind === "secret" ? (
      <SchemaSecretControl id={id} saved={secretSaved} disabled={disabled} copy={copy} onSave={onSecret} />
    ) : (
      <SchemaScalarControl id={id} field={field} value={value} disabled={disabled} locale={locale} onCommit={onCommit} />
    );
  return (
    <div className={`plugin-panel__schema-row${block ? " plugin-schema__row--block" : ""}`} data-schema-field={fieldKey}>
      <div className="plugin-panel__schema-copy">
        <label className="plugin-panel__schema-label" htmlFor={id} id={block ? `${id}-label` : undefined}>
          {label}
        </label>
        {desc ? <span className="plugin-panel__schema-desc">{desc}</span> : null}
      </div>
      <div className="plugin-panel__schema-control">{control}</div>
    </div>
  );
}
