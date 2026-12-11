import { Plus, X } from "lucide-react";
import type { SchemaFormCopy } from "./SchemaFieldRow";
import { blankValue, canAddItem, canRemoveItem, listOf, type SchemaField, type SchemaJson } from "./schemaFields";
import { SchemaObjectFields } from "./SchemaObjectFields";
import { SchemaScalarControl } from "./SchemaScalarControl";

type Props = {
  id: string;
  field: SchemaField;
  value: SchemaJson | undefined;
  disabled: boolean;
  locale: string;
  copy: SchemaFormCopy;
  onCommit: (value: SchemaJson) => void;
};

export function SchemaListField({ id, field, value, disabled, locale, copy, onCommit }: Props) {
  const items = listOf(value);
  const itemField: SchemaField = field.items ?? { type: "string" };
  const objects = itemField.type === "object";
  const replace = (index: number, next: SchemaJson) => onCommit(items.map((item, at) => (at === index ? next : item)));
  const removable = !disabled && canRemoveItem(field, items.length);
  return (
    <div className="plugin-schema__list" role="group" aria-labelledby={`${id}-label`}>
      {items.length === 0 ? <p className="plugin-schema__empty">{copy.emptyList}</p> : null}
      {items.length > 0 ? (
        <ol className="plugin-schema__items">
          {items.map((item, index) => (
            <li key={index} className={`plugin-schema__item${objects ? " plugin-schema__item--object" : ""}`} data-schema-item={index}>
              {objects ? (
                <SchemaObjectFields id={`${id}-${index}`} field={itemField} value={item} disabled={disabled} locale={locale} onCommit={(next) => replace(index, next)} />
              ) : (
                <SchemaScalarControl id={`${id}-${index}`} field={itemField} value={item} disabled={disabled} locale={locale} label={copy.itemLabel(index + 1)} onCommit={(next) => replace(index, next)} />
              )}
              <button
                type="button"
                className="plugin-icon-btn plugin-schema__remove"
                aria-label={copy.removeItem(index + 1)}
                title={copy.removeItem(index + 1)}
                disabled={!removable}
                onClick={() => onCommit(items.filter((_, at) => at !== index))}
              >
                <X size={13} strokeWidth={2.2} aria-hidden="true" />
              </button>
            </li>
          ))}
        </ol>
      ) : null}
      <button type="button" className="plugin-panel__btn plugin-schema__add" disabled={disabled || !canAddItem(field, items.length)} onClick={() => onCommit([...items, blankValue(itemField)])}>
        <Plus size={12} strokeWidth={2.2} aria-hidden="true" />
        <span>{copy.addItem}</span>
      </button>
    </div>
  );
}
