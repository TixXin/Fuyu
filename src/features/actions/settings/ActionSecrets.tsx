import { useEffect, useState } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { useErrorText, useTranslation } from "../../../i18n";
import { actionsClient } from "./useActionList.ts";

type SecretStatus = { names: string[]; missing: string[] };

export function ActionSecrets({ actionId, names }: { actionId: string; names: readonly string[] }) {
  const t = useTranslation().settings.actions;
  const errorText = useErrorText();
  const [status, setStatus] = useState<SecretStatus | null>(null);
  const [values, setValues] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const key = names.join("\n");

  useEffect(() => {
    let live = true;
    actionsClient
      .secrets({ id: actionId })
      .then((next) => live && setStatus(next))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [actionId, key]);

  const apply = (task: Promise<SecretStatus>, name: string) => {
    setError(null);
    void task
      .then((next) => {
        setStatus(next);
        setValues((now) => ({ ...now, [name]: "" }));
      })
      .catch((failure: unknown) => setError(errorText(failure)));
  };

  return (
    <SettingsGroup title={t.secretsTitle} footer={t.secretsHint}>
      {names.map((name) => {
        const missing = status ? status.missing.includes(name) : true;
        return (
          <div key={name} className="actions-secret" data-secret={name} data-missing={missing ? "true" : "false"}>
            <span className="actions-secret__name">{name}</span>
            <span className={missing ? "actions-tag actions-tag--warn" : "actions-tag actions-tag--none"}>{missing ? t.secretMissing : t.secretSet}</span>
            <SettingsInput type="password" autoComplete="off" aria-label={name} placeholder={t.secretPlaceholder} value={values[name] ?? ""} onChange={(event) => setValues((now) => ({ ...now, [name]: event.target.value }))} />
            <button className="actions-btn actions-btn--sm" type="button" disabled={!values[name]} onClick={() => apply(actionsClient.setSecret({ id: actionId, name, value: values[name] ?? "" }), name)}>
              {t.secretSave}
            </button>
            {missing ? null : (
              <button className="actions-btn actions-btn--sm actions-btn--ghost" type="button" onClick={() => apply(actionsClient.removeSecret({ id: actionId, name }), name)}>
                {t.secretRemove}
              </button>
            )}
          </div>
        );
      })}
      {error ? <p className="actions-row__error" role="alert">{error}</p> : null}
    </SettingsGroup>
  );
}
