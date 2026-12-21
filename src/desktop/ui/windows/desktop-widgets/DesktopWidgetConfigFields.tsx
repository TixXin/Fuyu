import { useEffect, useState } from "react";
import {
  coerceConfigFieldValue,
  coerceScalarFieldValue,
  type ConfigSchemaField,
  type ConfigSchemaScalarField,
} from "./configSchemaFields.ts";
import "./DesktopWidgetConfigFields.css";

type ScalarControlProps = {
  field: ConfigSchemaScalarField;
  value: unknown;
  onCommit: (nextValue: unknown) => void;
};

function ScalarFieldControl({ field, value, onCommit }: ScalarControlProps) {
  const effective = value !== undefined ? value : field.defaultValue;
  const [draft, setDraft] = useState<string>(() => (effective === undefined || effective === null ? "" : String(effective)));

  useEffect(() => {
    setDraft(effective === undefined || effective === null ? "" : String(effective));
  }, [effective]);

  if (field.kind === "boolean") {
    const checked = effective === true;
    return (
      <div className="desktop-widget-config__field" data-config-key={field.key} data-config-kind="boolean">
        <button
          type="button"
          className="desktop-widget-popover__chip"
          aria-pressed={checked}
          onClick={() => onCommit(!checked)}
        >
          {field.label}: {checked ? "ON" : "OFF"}
        </button>
        {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
      </div>
    );
  }

  if (field.kind === "enum") {
    if (field.options.length > 5) {
      return (
        <label className="desktop-widget-config__field" data-config-key={field.key} data-config-kind="enum">
          <span className="desktop-widget-popover__meta">{field.label}</span>
          <select
            className="desktop-widget-config__select"
            aria-label={field.label}
            value={String(effective ?? "")}
            onChange={(event) => {
              const res = coerceScalarFieldValue(field, event.target.value);
              if (res.ok) onCommit(res.value);
            }}
          >
            {field.options.map((opt) => {
              const str = String(opt);
              return (
                <option key={str} value={str}>
                  {str}
                </option>
              );
            })}
          </select>
          {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
        </label>
      );
    }
    return (
      <div className="desktop-widget-config__field" data-config-key={field.key} data-config-kind="enum">
        <div className="desktop-widget-popover__seg">
          <span className="desktop-widget-popover__meta">{field.label}</span>
          {field.options.map((opt) => {
            const str = String(opt);
            return (
              <button
                key={str}
                type="button"
                className="desktop-widget-popover__chip"
                aria-pressed={effective === opt}
                onClick={() => onCommit(opt)}
              >
                {str}
              </button>
            );
          })}
        </div>
        {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
      </div>
    );
  }

  const commitDraft = (raw: string) => {
    const res = coerceScalarFieldValue(field, raw);
    if (res.ok) {
      setDraft(String(res.value));
      if (res.value !== effective) onCommit(res.value);
    } else {
      setDraft(effective === undefined || effective === null ? "" : String(effective));
    }
  };

  if (field.kind !== "string") {
    const step = field.multipleOf ?? (field.kind === "integer" ? 1 : "any");
    return (
      <label className="desktop-widget-config__field" data-config-key={field.key} data-config-kind={field.kind}>
        <span className="desktop-widget-popover__meta">{field.label}</span>
        <input
          type="number"
          className="desktop-widget-config__input"
          aria-label={field.label}
          value={draft}
          min={field.minimum}
          max={field.maximum}
          step={step}
          onChange={(event) => {
            const nextRaw = event.target.value;
            setDraft(nextRaw);
            const res = coerceScalarFieldValue(field, nextRaw);
            if (res.ok) onCommit(res.value);
          }}
          onBlur={(event) => commitDraft(event.target.value)}
        />
        {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
      </label>
    );
  }

  return (
    <label className="desktop-widget-config__field" data-config-key={field.key} data-config-kind="string">
      <span className="desktop-widget-popover__meta">{field.label}</span>
      <input
        type="text"
        className="desktop-widget-config__input"
        aria-label={field.label}
        value={draft}
        maxLength={field.maxLength}
        onChange={(event) => {
          const nextRaw = event.target.value;
          setDraft(nextRaw);
          const res = coerceScalarFieldValue(field, nextRaw);
          if (res.ok) onCommit(res.value);
        }}
        onBlur={(event) => commitDraft(event.target.value)}
      />
      {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
    </label>
  );
}

export function DesktopWidgetConfigFields({
  fields,
  config,
  heading,
  onPatchConfig,
}: {
  fields: readonly ConfigSchemaField[];
  config?: Record<string, unknown>;
  heading: string;
  onPatchConfig: (patch: Record<string, unknown>) => void;
}) {
  if (fields.length === 0) return null;

  return (
    <div className="desktop-widget-popover__section desktop-widget-config">
      <span className="desktop-widget-popover__label">{heading}</span>
      {fields.map((field) => {
        const current = config?.[field.key];
        if (field.kind === "array") {
          const list = Array.isArray(current) ? current : field.defaultValue;
          if (field.itemEnum && field.itemEnum.length > 0) {
            const selected = new Set(list.map((v) => String(v)));
            return (
              <div key={field.key} className="desktop-widget-config__field" data-config-key={field.key} data-config-kind="array">
                <span className="desktop-widget-popover__meta">{field.label}</span>
                <div className="desktop-widget-popover__seg">
                  {field.itemEnum.map((opt) => {
                    const str = String(opt);
                    const active = selected.has(str);
                    return (
                      <button
                        key={str}
                        type="button"
                        className="desktop-widget-popover__chip"
                        aria-pressed={active}
                        onClick={() => {
                          const nextItems = active
                            ? list.filter((item) => String(item) !== str)
                            : [...list, opt];
                          const res = coerceConfigFieldValue(field, nextItems);
                          if (res.ok) onPatchConfig({ [field.key]: res.value });
                        }}
                      >
                        {str}
                      </button>
                    );
                  })}
                </div>
                {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
              </div>
            );
          }
          const joined = list.map((item) => String(item)).join(", ");
          return (
            <label key={field.key} className="desktop-widget-config__field" data-config-key={field.key} data-config-kind="array">
              <span className="desktop-widget-popover__meta">{field.label}</span>
              <input
                type="text"
                className="desktop-widget-config__input"
                aria-label={field.label}
                defaultValue={joined}
                onChange={(event) => {
                  const res = coerceConfigFieldValue(field, event.target.value);
                  if (res.ok) onPatchConfig({ [field.key]: res.value });
                }}
              />
              {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
            </label>
          );
        }

        if (field.kind === "object") {
          const objVal =
            typeof current === "object" && current !== null && !Array.isArray(current)
              ? (current as Record<string, unknown>)
              : field.defaultValue;
          return (
            <div key={field.key} className="desktop-widget-config__object" data-config-key={field.key} data-config-kind="object">
              <span className="desktop-widget-popover__meta">{field.label}</span>
              {field.description ? <span className="desktop-widget-config__hint">{field.description}</span> : null}
              {field.subFields.map((sub) => (
                <ScalarFieldControl
                  key={sub.key}
                  field={sub}
                  value={objVal[sub.key]}
                  onCommit={(subNext) => onPatchConfig({ [field.key]: { ...objVal, [sub.key]: subNext } })}
                />
              ))}
            </div>
          );
        }

        return (
          <ScalarFieldControl
            key={field.key}
            field={field}
            value={current}
            onCommit={(nextVal) => onPatchConfig({ [field.key]: nextVal })}
          />
        );
      })}
    </div>
  );
}
