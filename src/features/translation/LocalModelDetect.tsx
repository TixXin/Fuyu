import { useState } from "react";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { useErrorText, useTranslation } from "../../i18n";
import { detectLocalModels, type LocalServer } from "./api";

const SERVER_NAMES: Record<LocalServer["server"], string> = { ollama: "Ollama", lmstudio: "LM Studio" };
const SEPARATOR = "\n";

export function LocalModelDetect({ onPick }: { onPick: (baseUrl: string, model: string) => void }) {
  const t = useTranslation();
  const errorText = useErrorText();
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState<LocalServer[] | null>(null);
  const [error, setError] = useState("");

  const detect = async () => {
    setBusy(true);
    setError("");
    try {
      setFound(await detectLocalModels());
    } catch (failure) {
      setFound(null);
      setError(errorText(failure));
    } finally {
      setBusy(false);
    }
  };

  const models = (found ?? []).flatMap((server) => server.models.map((model) => ({ value: `${server.baseUrl}${SEPARATOR}${model}`, label: `${model} · ${SERVER_NAMES[server.server]}` })));
  const status = busy ? t.translator.localDetecting : error || (found === null ? t.translator.localModelsHint : models.length ? t.translator.localFound(models.length) : t.translator.localNone);

  return (
    <SettingsRow
      since="off"
      title={t.translator.localModels}
      description={<span role={error ? "alert" : "status"} className={error ? "translation-settings__error" : undefined}>{status}</span>}
      control={
        <div className="translation-settings__local">
          {models.length > 0 && (
            <SettingsSelect
              value=""
              options={[{ value: "", label: t.translator.localPick }, ...models]}
              ariaLabel={t.translator.localPick}
              onChange={(picked) => {
                const [baseUrl, model] = picked.split(SEPARATOR);
                if (baseUrl && model) onPick(baseUrl, model);
              }}
            />
          )}
          <SettingsLinkButton disabled={busy} onClick={() => void detect()}>{busy ? t.translator.localDetecting : t.translator.localDetect}</SettingsLinkButton>
        </div>
      }
    />
  );
}
