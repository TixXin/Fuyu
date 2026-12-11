import type { FormEvent } from "react";
import type { FormView, ViewFormField } from "@fuyu/plugin-services";
import { useTranslation } from "../../../i18n";
import { textOf, type FormValue, type ViewLocale } from "./viewModel.ts";

type Props = {
  view: FormView;
  values: Readonly<Record<string, FormValue>>;
  invalid: string | null;
  locale: ViewLocale;
  submitKey: string;
  onChange: (id: string, value: FormValue) => void;
  onSubmit: () => void;
};

function Control({ field, value, locale, onChange }: { field: ViewFormField; value: FormValue; locale: ViewLocale; onChange: (value: FormValue) => void }) {
  const id = `search-view-field-${field.id}`;
  const placeholder = textOf(field.placeholder, locale) || undefined;
  if (field.type === "checkbox") {
    return <input id={id} className="search-view__checkbox" type="checkbox" checked={value === true} onChange={(event) => onChange(event.target.checked)} />;
  }
  if (field.type === "select") {
    return (
      <select id={id} className="search-view__input" value={String(value ?? "")} onChange={(event) => onChange(event.target.value)}>
        {(field.options ?? []).map((option) => (
          <option key={option.value} value={option.value}>
            {textOf(option.title, locale)}
          </option>
        ))}
      </select>
    );
  }
  if (field.type === "textarea") {
    return <textarea id={id} className="search-view__input search-view__textarea" rows={3} value={String(value ?? "")} placeholder={placeholder} onChange={(event) => onChange(event.target.value)} />;
  }
  return (
    <input
      id={id}
      className="search-view__input"
      type={field.type === "number" ? "number" : field.type === "date" ? "date" : "text"}
      value={value === null || value === undefined ? "" : String(value)}
      placeholder={placeholder}
      spellCheck={false}
      onChange={(event) => onChange(field.type === "number" ? (event.target.value === "" ? null : Number(event.target.value)) : event.target.value)}
    />
  );
}

export function ViewForm({ view, values, invalid, locale, submitKey, onChange, onSubmit }: Props) {
  const t = useTranslation().search.view;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    onSubmit();
  };
  return (
    <form className="search-view__form" onSubmit={submit} noValidate>
      {view.fields.map((field) => (
        <div key={field.id} className={`search-view__field${field.type === "checkbox" ? " search-view__field--inline" : ""}${invalid === field.id ? " search-view__field--invalid" : ""}`}>
          <label className="search-view__label" htmlFor={`search-view-field-${field.id}`}>
            {textOf(field.title, locale)}
            {field.required && <span className="search-view__required" aria-hidden="true">*</span>}
          </label>
          <Control field={field} value={values[field.id] ?? null} locale={locale} onChange={(value) => onChange(field.id, value)} />
          {field.info !== undefined && <span className="search-view__info">{textOf(field.info, locale)}</span>}
        </div>
      ))}
      <div className="search-view__form-footer">
        <span className="search-view__form-hint">{t.submitHint(submitKey)}</span>
        <button className="search-view__submit" type="submit">
          {textOf(view.submit.title, locale)}
        </button>
      </div>
    </form>
  );
}
