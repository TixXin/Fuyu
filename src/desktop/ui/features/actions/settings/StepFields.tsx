import { SettingsInput } from "../../../components/settings/SettingsInput";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useTranslation } from "../../../i18n";
import { ActionField } from "./ActionField";
import { StepFieldsMore } from "./StepFieldsMore";
import { numberOrUndefined, type StepKit } from "./stepKit.ts";
import { siteOf, SEARCH_SITES } from "./templates.ts";
import { TemplateInput } from "./TemplateInput";
import { SHOW_ACTIONS, TRANSFORM_OPS } from "./validator.ts";

const CUSTOM_SITE = "custom";

export function StepFields({ kit }: { kit: StepKit }) {
  const t = useTranslation().settings.actions;
  const f = t.fields;
  const { step, readOnly } = kit;

  const template = (field: string, label: string, options: { multiline?: boolean; encode?: boolean; monospace?: boolean; wide?: boolean } = {}) => (
    <ActionField label={label} htmlFor={kit.idFor(field)} invalid={kit.invalid(field)} wide={options.wide ?? options.multiline}>
      <TemplateInput
        id={kit.idFor(field)}
        value={kit.text(field)}
        variables={kit.variables}
        multiline={options.multiline}
        monospace={options.monospace}
        readOnly={readOnly}
        invalid={kit.invalid(field)}
        onChange={(value) => kit.set(field, value)}
        tokenOf={(choice) => kit.tokenOf(choice, options.encode === true)}
      />
    </ActionField>
  );
  const plain = (field: string, label: string, hint?: string) => (
    <ActionField label={label} htmlFor={kit.idFor(field)} invalid={kit.invalid(field)} hint={hint}>
      <SettingsInput id={kit.idFor(field)} value={kit.text(field)} readOnly={readOnly} aria-invalid={kit.invalid(field) || undefined} onChange={(event) => kit.set(field, event.target.value)} />
    </ActionField>
  );
  const number = (field: string, label: string) => (
    <ActionField label={label} htmlFor={kit.idFor(field)} invalid={kit.invalid(field)}>
      <SettingsInput id={kit.idFor(field)} inputMode="numeric" value={kit.text(field)} readOnly={readOnly} onChange={(event) => kit.set(field, numberOrUndefined(event.target.value))} />
    </ActionField>
  );
  const check = (field: string, label: string) => (
    <label className="actions-check">
      <input type="checkbox" checked={step[field] === true} disabled={readOnly} onChange={(event) => kit.set(field, event.target.checked ? true : undefined)} />
      <span>{label}</span>
    </label>
  );

  switch (step.type) {
    case "transform": {
      const op = typeof step.op === "string" ? step.op : "trim";
      return (
        <>
          <ActionField label={f.op}>
            <SettingsSelect value={op} ariaLabel={f.op} disabled={readOnly} options={TRANSFORM_OPS.map((value) => ({ value, label: t.ops[value] ?? value }))} onChange={(value) => kit.set("op", value)} />
          </ActionField>
          {template("text", f.text, { multiline: op === "template" })}
          {op === "replace" || op === "extract" ? plain("pattern", f.pattern) : null}
          {op === "replace" ? template("replacement", f.replacement) : null}
          {op === "extract" ? number("group", f.group) : null}
          {op === "replace" || op === "extract" ? check("ignoreCase", f.ignoreCase) : null}
          {op === "json-get" ? plain("path", f.path) : null}
          {op === "timestamp-to-date" || op === "date-to-timestamp" ? (
            <ActionField label={f.unit}>
              <SettingsSelect
                value={typeof step.unit === "string" ? step.unit : op === "timestamp-to-date" ? "auto" : "s"}
                ariaLabel={f.unit}
                disabled={readOnly}
                options={(op === "timestamp-to-date" ? ["auto", "s", "ms"] : ["s", "ms"]).map((value) => ({ value, label: value }))}
                onChange={(value) => kit.set("unit", value)}
              />
            </ActionField>
          ) : null}
        </>
      );
    }
    case "show": {
      const chosen = Array.isArray(step.actions) ? step.actions : [];
      const localized = typeof step.text === "object" && step.text !== null ? (step.text as Record<string, unknown>) : null;
      return (
        <>
          {localized
            ? (["zh-CN", "en"] as const).map((lang) => (
                <ActionField key={lang} label={`${f.text} · ${lang}`} htmlFor={kit.idFor(`text.${lang}`)} invalid={kit.invalid("text")} wide>
                  <TemplateInput
                    id={kit.idFor(`text.${lang}`)}
                    value={typeof localized[lang] === "string" ? localized[lang] : ""}
                    variables={kit.variables}
                    multiline
                    readOnly={readOnly}
                    onChange={(value) => kit.set("text", { ...localized, [lang]: value })}
                    tokenOf={(choice) => kit.tokenOf(choice, false)}
                  />
                </ActionField>
              ))
            : template("text", f.text, { multiline: true })}
          <div className="actions-field actions-field--wide">
            <span className="actions-field__label">{f.showActions}</span>
            <span className="actions-checks">
              {SHOW_ACTIONS.map((name) => (
                <label key={name} className="actions-check">
                  <input
                    type="checkbox"
                    checked={chosen.includes(name)}
                    disabled={readOnly}
                    onChange={(event) => {
                      const next = SHOW_ACTIONS.filter((item) => (item === name ? event.target.checked : chosen.includes(item)));
                      kit.set("actions", next.length > 0 ? next : undefined);
                    }}
                  />
                  <span>{f.showAction[name]}</span>
                </label>
              ))}
            </span>
          </div>
        </>
      );
    }
    case "copy":
      return template("text", f.text, { multiline: true });
    case "paste":
      return (
        <>
          {template("text", f.text, { multiline: true })}
          {check("enter", f.enter)}
        </>
      );
    case "openUrl": {
      const site = siteOf(step.url);
      return (
        <>
          <ActionField label={f.site}>
            <SettingsSelect
              value={site ? site.key : CUSTOM_SITE}
              ariaLabel={f.site}
              disabled={readOnly}
              options={[...SEARCH_SITES.map((item) => ({ value: item.key, label: item.key })), { value: CUSTOM_SITE, label: f.siteCustom }]}
              onChange={(value) => {
                const picked = SEARCH_SITES.find((item) => item.key === value);
                if (picked) kit.set("url", picked.url);
              }}
            />
          </ActionField>
          {template("url", f.url, { encode: true, monospace: true, wide: true })}
        </>
      );
    }
    case "todo":
      return (
        <>
          {template("title", f.todoTitle)}
          {template("date", f.todoDate)}
          {template("project", f.todoProject)}
          {template("note", f.todoNote, { multiline: true })}
        </>
      );
    case "note":
      return template("append", f.append, { multiline: true });
    default:
      return <StepFieldsMore kit={kit} template={template} plain={plain} />;
  }
}
