import { objectOf, resolveSchemaText, type SchemaField, type SchemaJson } from "./schemaFields";
import { SchemaScalarControl } from "./SchemaScalarControl";

type Props = {
  id: string;
  field: SchemaField;
  value: SchemaJson | undefined;
  disabled: boolean;
  locale: string;
  onCommit: (value: SchemaJson) => void;
};

export function SchemaObjectFields({ id, field, value, disabled, locale, onCommit }: Props) {
  const current = objectOf(value);
  return (
    <div className="plugin-schema__object">
      {Object.entries(field.properties ?? {}).map(([key, sub]) => {
        const subId = `${id}-${key}`;
        return (
          <div key={key} className="plugin-schema__sub" data-schema-sub={key}>
            <label className="plugin-schema__sub-label" htmlFor={subId}>
              {resolveSchemaText(sub.title, locale, key)}
            </label>
            <SchemaScalarControl
              id={subId}
              field={sub}
              value={current[key] ?? sub.default}
              disabled={disabled}
              locale={locale}
              onCommit={(next) => onCommit({ ...current, [key]: next })}
            />
          </div>
        );
      })}
    </div>
  );
}
