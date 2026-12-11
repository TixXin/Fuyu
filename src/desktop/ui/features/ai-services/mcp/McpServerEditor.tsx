import { X } from "lucide-react";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useTranslation } from "../../../i18n";
import type { McpTransport } from "./api.ts";
import { draftProblem, emptyField, type McpDraft, type McpDraftField } from "./mcpForm.ts";

function FieldRows({ fields, onChange, title }: { fields: McpDraftField[]; onChange: (fields: McpDraftField[]) => void; title: string }) {
  const text = useTranslation().settings.translation.mcp;
  const update = (at: number, patch: Partial<McpDraftField>) => onChange(fields.map((field, index) => (index === at ? { ...field, ...patch } : field)));
  return (
    <fieldset className="mcp-editor__fields">
      <legend className="mcp-editor__label">{title}</legend>
      {fields.map((field, at) => (
        <div className="mcp-editor__field" key={at} data-mcp-field={field.name}>
          <SettingsInput monospace aria-label={text.fieldName} placeholder={text.fieldName} value={field.name} onChange={(event) => update(at, { name: event.currentTarget.value })} />
          <SettingsInput
            monospace
            type={field.secret ? "password" : "text"}
            aria-label={text.fieldValue}
            placeholder={field.stored ? text.secretStored : text.fieldValue}
            value={field.value}
            onChange={(event) => update(at, { value: event.currentTarget.value })}
          />
          <label className="mcp-editor__secret">
            <input type="checkbox" checked={field.secret} onChange={(event) => update(at, { secret: event.currentTarget.checked, stored: event.currentTarget.checked && field.stored })} />
            {text.secret}
          </label>
          <button type="button" className="mcp-editor__remove" aria-label={text.removeField} title={text.removeField} onClick={() => onChange(fields.filter((_, index) => index !== at))}>
            <X size={13} aria-hidden="true" />
          </button>
        </div>
      ))}
      <SettingsLinkButton onClick={() => onChange([...fields, emptyField()])}>{text.addField}</SettingsLinkButton>
    </fieldset>
  );
}

export function McpServerEditor({
  draft,
  setDraft,
  busy,
  error,
  onSave,
  onCancel,
}: {
  draft: McpDraft;
  setDraft: (draft: McpDraft) => void;
  busy: boolean;
  error: string | null;
  onSave: () => void;
  onCancel: () => void;
}) {
  const text = useTranslation().settings.translation.mcp;
  const set = (patch: Partial<McpDraft>) => setDraft({ ...draft, ...patch });
  const stdio = draft.transport === "stdio";
  const options = [
    { value: "stdio" as McpTransport, label: text.stdio },
    { value: "http" as McpTransport, label: text.http },
  ];
  return (
    <div className="mcp-editor" data-mcp-editor={draft.id ?? "new"}>
      <label className="mcp-editor__row">
        <span className="mcp-editor__label">{text.name}</span>
        <SettingsInput value={draft.name} maxLength={64} onChange={(event) => set({ name: event.currentTarget.value })} />
      </label>
      <div className="mcp-editor__row">
        <span className="mcp-editor__label">{text.transport}</span>
        <SettingsSelect value={draft.transport} options={options} ariaLabel={text.transport} onChange={(transport) => set({ transport })} />
      </div>
      {stdio ? (
        <>
          <label className="mcp-editor__row">
            <span className="mcp-editor__label">{text.command}</span>
            <SettingsInput monospace placeholder="npx" value={draft.command} onChange={(event) => set({ command: event.currentTarget.value })} />
          </label>
          <label className="mcp-editor__row">
            <span className="mcp-editor__label">{text.args}</span>
            <textarea className="settings-input settings-input--mono mcp-editor__args" spellCheck={false} rows={3} placeholder={text.argsPlaceholder} value={draft.argsText} onChange={(event) => set({ argsText: event.currentTarget.value })} />
          </label>
          <label className="mcp-editor__row">
            <span className="mcp-editor__label">{text.cwd}</span>
            <SettingsInput monospace value={draft.cwd} onChange={(event) => set({ cwd: event.currentTarget.value })} />
          </label>
          <FieldRows title={text.env} fields={draft.env} onChange={(env) => set({ env })} />
        </>
      ) : (
        <>
          <label className="mcp-editor__row">
            <span className="mcp-editor__label">{text.url}</span>
            <SettingsInput monospace placeholder="https://" value={draft.url} onChange={(event) => set({ url: event.currentTarget.value })} />
          </label>
          <FieldRows title={text.headers} fields={draft.headers} onChange={(headers) => set({ headers })} />
        </>
      )}
      {error ? <p className="mcp-servers__error" role="alert">{error}</p> : null}
      <div className="mcp-editor__actions">
        <SettingsLinkButton disabled={busy || draftProblem(draft) !== null} onClick={onSave}>{text.save}</SettingsLinkButton>
        <SettingsLinkButton disabled={busy} onClick={onCancel}>{text.cancel}</SettingsLinkButton>
      </div>
    </div>
  );
}
