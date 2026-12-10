import { useState, type ReactNode } from "react";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useTranslation } from "../../../i18n";
import { ActionField } from "./ActionField";
import { argsToText, headersToText, numberOrUndefined, textToArgs, textToHeaders, type StepKit } from "./stepKit.ts";
import { TemplateInput } from "./TemplateInput";
import { AI_TASKS, HTTP_METHODS } from "./validator.ts";

type TemplateField = (field: string, label: string, options?: { multiline?: boolean; encode?: boolean; monospace?: boolean; wide?: boolean }) => ReactNode;
type PlainField = (field: string, label: string, hint?: string) => ReactNode;

const CUSTOM = "custom";
const jsonText = (value: unknown) => (value === undefined ? "" : JSON.stringify(value, null, 2));

export function StepFieldsMore({ kit, template, plain }: { kit: StepKit; template: TemplateField; plain: PlainField }) {
  const t = useTranslation().settings.actions;
  const f = t.fields;
  const { step, readOnly } = kit;
  const [headers, setHeaders] = useState(() => headersToText(step.headers));
  const [args, setArgs] = useState(() => jsonText(step.args));
  const [argsBad, setArgsBad] = useState(false);

  const number = (field: string, label: string) => (
    <ActionField label={label} htmlFor={kit.idFor(field)} invalid={kit.invalid(field)}>
      <SettingsInput id={kit.idFor(field)} inputMode="numeric" value={kit.text(field)} readOnly={readOnly} onChange={(event) => kit.set(field, numberOrUndefined(event.target.value))} />
    </ActionField>
  );

  switch (step.type) {
    case "http":
      return (
        <>
          <ActionField label={f.method}>
            <SettingsSelect value={typeof step.method === "string" ? step.method : "GET"} ariaLabel={f.method} disabled={readOnly} options={HTTP_METHODS.map((value) => ({ value, label: value }))} onChange={(value) => kit.set("method", value)} />
          </ActionField>
          {template("url", f.url, { encode: true, monospace: true, wide: true })}
          <ActionField label={f.headers} htmlFor={kit.idFor("headers")} hint={f.headersHint} invalid={kit.invalid("headers")} wide>
            <textarea
              id={kit.idFor("headers")}
              className="settings-input settings-input--mono actions-field__input actions-field__input--area"
              rows={2}
              spellCheck={false}
              value={headers}
              readOnly={readOnly}
              onChange={(event) => {
                setHeaders(event.target.value);
                kit.set("headers", textToHeaders(event.target.value));
              }}
            />
          </ActionField>
          {step.method === "GET" || step.method === "HEAD" ? null : template("body", f.body, { multiline: true, monospace: true })}
          {plain("pick", f.pick)}
          {number("timeoutMs", f.timeout)}
        </>
      );
    case "ai": {
      const task = typeof step.prompt === "string" ? CUSTOM : typeof step.task === "string" ? step.task : "summarize";
      return (
        <>
          <ActionField label={f.aiMode}>
            <SettingsSelect
              value={task}
              ariaLabel={f.aiMode}
              disabled={readOnly}
              options={[...AI_TASKS.map((value) => ({ value, label: t.aiTasks[value] })), { value: CUSTOM, label: f.aiCustom }]}
              onChange={(value) => {
                if (value === CUSTOM) {
                  kit.set("task", undefined);
                  kit.set("prompt", typeof step.prompt === "string" ? step.prompt : t.aiTasks.summarize);
                } else {
                  kit.set("prompt", undefined);
                  kit.set("task", value);
                }
              }}
            />
          </ActionField>
          {task === CUSTOM ? template("prompt", f.aiPrompt, { multiline: true }) : null}
          {template("text", f.text, { multiline: true })}
        </>
      );
    }
    case "command":
      return (
        <>
          {plain("plugin", f.plugin)}
          {plain("command", f.command)}
          <ActionField label={f.args} htmlFor={kit.idFor("args")} hint={argsBad ? f.argsJsonHint : undefined} invalid={argsBad || kit.invalid("args")} wide>
            <textarea
              id={kit.idFor("args")}
              className="settings-input settings-input--mono actions-field__input actions-field__input--area"
              rows={2}
              spellCheck={false}
              value={args}
              readOnly={readOnly}
              onChange={(event) => {
                const text = event.target.value;
                setArgs(text);
                if (text.trim() === "") {
                  setArgsBad(false);
                  kit.set("args", undefined);
                  return;
                }
                try {
                  kit.set("args", JSON.parse(text));
                  setArgsBad(false);
                } catch {
                  setArgsBad(true);
                }
              }}
            />
          </ActionField>
        </>
      );
    case "run":
      return (
        <>
          {plain("program", f.program)}
          <ActionField label={f.runArgs} htmlFor={kit.idFor("args")} hint={f.runArgsHint} invalid={kit.invalid("args")} wide>
            <TemplateInput
              id={kit.idFor("args")}
              value={argsToText(step.args)}
              variables={kit.variables}
              multiline
              monospace
              readOnly={readOnly}
              onChange={(value) => kit.set("args", textToArgs(value))}
              tokenOf={(choice) => kit.tokenOf(choice, false)}
            />
          </ActionField>
          {plain("cwd", f.cwd)}
          {template("stdin", f.stdin, { multiline: true })}
          {number("timeoutMs", f.timeout)}
        </>
      );
    default:
      return null;
  }
}
