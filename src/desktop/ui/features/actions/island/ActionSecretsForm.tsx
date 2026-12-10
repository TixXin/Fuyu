import { useState, type FormEvent } from "react";
import { KeyRound } from "lucide-react";
import { useTranslation } from "../../../i18n";

type ActionSecretsFormProps = {
  title: string;
  names: readonly string[];
  submitting: boolean;
  failed: boolean;
  onSubmit: (values: Record<string, string>) => void;
  onCancel: () => void;
};

export function ActionSecretsForm({ title, names, submitting, failed, onSubmit, onCancel }: ActionSecretsFormProps) {
  const t = useTranslation().actions;
  const [values, setValues] = useState<Record<string, string>>({});
  const filled = names.every((name) => (values[name] ?? "").trim() !== "");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (filled && !submitting) onSubmit(values);
  };
  return (
    <form className="action-prompt" data-kind="secrets" onSubmit={submit} aria-label={t.secrets.title(title)}>
      <h3 className="action-prompt__title">
        <KeyRound size={14} strokeWidth={2} aria-hidden="true" />
        <span>{t.secrets.title(title)}</span>
      </h3>
      <p className="action-prompt__hint">{t.secrets.hint}</p>
      <div className="action-prompt__fields">
        {names.map((name, index) => (
          <label key={name} className="action-prompt__field" htmlFor={`action-secret-${name}`}>
            <span className="action-prompt__label action-prompt__label--code">{name}</span>
            <input
              id={`action-secret-${name}`}
              className="action-prompt__input"
              type="password"
              autoComplete="off"
              spellCheck={false}
              autoFocus={index === 0}
              placeholder={t.secrets.placeholder(name)}
              value={values[name] ?? ""}
              onChange={(event) => setValues((now) => ({ ...now, [name]: event.target.value }))}
            />
          </label>
        ))}
      </div>
      {failed && <p className="action-prompt__error" role="alert">{t.secrets.failed}</p>}
      <div className="action-prompt__buttons">
        <button type="button" className="action-prompt__button" onClick={onCancel}>{t.cancel}</button>
        <button type="submit" className="action-prompt__button action-prompt__button--primary" disabled={!filled || submitting}>{t.secrets.submit}</button>
      </div>
    </form>
  );
}
