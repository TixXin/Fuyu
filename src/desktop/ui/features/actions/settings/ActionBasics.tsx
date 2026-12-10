import { useId } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useLocale, useTranslation } from "../../../i18n";
import { ActionField } from "./ActionField";
import { inputOf, setDocField, setInput, textOf, type DraftDoc } from "./draft.ts";
import { MATCHES, SURFACES, type ActionProblem, type ActionSurface } from "./validator.ts";

const ANY = "any";
const REGEX = "regex";
const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export function ActionBasics({ doc, problems, readOnly, update }: { doc: DraftDoc; problems: readonly ActionProblem[]; readOnly: boolean; update: (change: (current: DraftDoc) => DraftDoc) => void }) {
  const t = useTranslation().settings.actions;
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const base = useId();
  const invalid = (field: string) => problems.some((problem) => problem.path === field || problem.path.startsWith(`${field}.`) || problem.path.startsWith(`${field}[`));
  const input = inputOf(doc);
  const accepts = isObject(doc.accepts) ? doc.accepts : {};
  const match = accepts.match;
  const matchValue = isObject(match) ? REGEX : typeof match === "string" ? match : ANY;
  const regex = isObject(match) && typeof match.regex === "string" ? match.regex : "";
  const surfaces = Array.isArray(doc.surfaces) ? (doc.surfaces as ActionSurface[]) : null;

  const setAccepts = (change: (current: Record<string, unknown>) => Record<string, unknown>) =>
    update((current) => ({ ...current, accepts: change(isObject(current.accepts) ? { ...current.accepts } : { input: "text" }) }));
  const setMatch = (value: string) =>
    setAccepts((current) => {
      if (value === ANY) delete current.match;
      else current.match = value === REGEX ? { regex: regex || "^.+$" } : value;
      return current;
    });
  const toggleSurface = (surface: ActionSurface, on: boolean) =>
    update((current) => {
      const list = Array.isArray(current.surfaces) ? (current.surfaces as ActionSurface[]) : [];
      const next = SURFACES.filter((item) => (item === surface ? on : list.includes(item)));
      return setDocField(current, "surfaces", next.length > 0 ? next : undefined);
    });

  return (
    <SettingsGroup title={t.basicsTitle} plain>
      <div className="actions-basics">
        <ActionField label={t.fieldTitle} htmlFor={`${base}-title`} invalid={invalid("title")}>
          <SettingsInput id={`${base}-title`} value={textOf(doc.title, lang)} readOnly={readOnly} onChange={(event) => update((current) => ({ ...current, title: event.target.value }))} />
        </ActionField>
        <ActionField label={t.fieldDescription} htmlFor={`${base}-description`} invalid={invalid("description")}>
          <SettingsInput id={`${base}-description`} value={textOf(doc.description, lang)} readOnly={readOnly} onChange={(event) => update((current) => setDocField(current, "description", event.target.value))} />
        </ActionField>
        <ActionField label={t.fieldInput} invalid={invalid("accepts.input")}>
          <SettingsSelect
            value={input}
            ariaLabel={t.fieldInput}
            disabled={readOnly}
            options={[
              { value: "text", label: t.inputText },
              { value: "none", label: t.inputNone },
            ]}
            onChange={(value) => update((current) => setInput(current, value))}
          />
        </ActionField>
        {input === "text" ? (
          <ActionField label={t.fieldMatch} invalid={invalid("accepts.match")}>
            <SettingsSelect
              value={matchValue}
              ariaLabel={t.fieldMatch}
              disabled={readOnly}
              options={[{ value: ANY, label: t.matchAny }, ...MATCHES.map((value) => ({ value, label: t.match[value] })), { value: REGEX, label: t.match.regex }]}
              onChange={setMatch}
            />
          </ActionField>
        ) : null}
        {matchValue === REGEX ? (
          <ActionField label={t.fieldRegex} htmlFor={`${base}-regex`} invalid={invalid("accepts.match")}>
            <SettingsInput id={`${base}-regex`} monospace value={regex} readOnly={readOnly} onChange={(event) => setAccepts((current) => ({ ...current, match: { regex: event.target.value } }))} />
          </ActionField>
        ) : null}
        <ActionField label={t.fieldKeyword} htmlFor={`${base}-keyword`} hint={t.fieldKeywordHint} invalid={invalid("keyword")}>
          <SettingsInput id={`${base}-keyword`} value={typeof doc.keyword === "string" ? doc.keyword : ""} readOnly={readOnly} onChange={(event) => update((current) => setDocField(current, "keyword", event.target.value))} />
        </ActionField>
        <div className="actions-field actions-field--wide" data-invalid={invalid("surfaces") || undefined}>
          <span className="actions-field__label">{t.fieldSurfaces}</span>
          <span className="actions-checks">
            <label className="actions-check">
              <input type="checkbox" checked={surfaces === null} disabled={readOnly} onChange={(event) => update((current) => setDocField(current, "surfaces", event.target.checked ? undefined : input === "text" ? ["clipboard", "selection"] : ["island"]))} />
              <span>{t.surfacesAuto}</span>
            </label>
            {SURFACES.map((surface) => (
              <label key={surface} className="actions-check">
                <input type="checkbox" checked={surfaces?.includes(surface) ?? false} disabled={readOnly || surfaces === null} onChange={(event) => toggleSurface(surface, event.target.checked)} />
                <span>{t.surfaces[surface]}</span>
              </label>
            ))}
          </span>
        </div>
        {problems.length > 0 ? (
          <ul className="actions-step__problems actions-field--wide" role="alert">
            {problems.map((problem, at) => (
              <li key={at}>
                {problem.path ? <code>{problem.path}</code> : null} {problem.message}
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </SettingsGroup>
  );
}
