import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { SettingsAdvanced } from "../../components/settings/SettingsAdvanced";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSecretRow } from "../../components/settings/SettingsSecretRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useFlash } from "../../components/settings/useFlash";
import { useErrorText, useTranslation } from "../../i18n";
import { deleteTranslationSecret, listProviderModels, saveTranslationSecret, translateText } from "./api";
import { LocalModelDetect } from "./LocalModelDetect";
import { AiCustomProfilesRow } from "./AiCustomProfilesRow";
import { AiProviderTogglesRow } from "./AiProviderTogglesRow";
import { filterEnabledProviderOptions, syncActiveCustomProfile } from "../../lib/ai-services/profiles";
import { isLoopbackCustomBaseUrl } from "../../lib/ai-services/providers";
import { canSeeImages, REASONING_EFFORTS, reasoningEffortFor, reasoningEffortOf, withImageModel, withReasoningEffort, type TranslationSettings } from "../../lib/ai-services/storage";
import { useTranslatorEngines } from "./useTranslatorEngines";
import "./AiServiceGroup.css";
import { isMacOS } from "../../lib/platform";

export function AiServiceGroup({ settings, setSettings, onSecretChange }: {
  settings: TranslationSettings;
  setSettings: Dispatch<SetStateAction<TranslationSettings>>;
  onSecretChange?: () => void;
}) {
  const t = useTranslation();
  const errorText = useErrorText();
  const [secretDraft, setSecretDraft] = useState("");
  const [savingSecret, setSavingSecret] = useState(false);
  const [testingProvider, setTestingProvider] = useState<string | null>(null);
  const [fetchingModels, setFetchingModels] = useState(false);
  const [remoteModels, setRemoteModels] = useState<{ key: string; list: string[] } | null>(null);
  const [fetchModelsError, setFetchModelsError] = useState<{ key: string; message: string } | null>(null);
  const [secretNotice, flashSecret] = useFlash<string>();
  const provider = settings.provider;
  const testingSecret = testingProvider === provider;
  const shownProvider = useRef(provider);
  useEffect(() => { shownProvider.current = provider; }, [provider]);
  const stillShown = () => shownProvider.current === provider;
  const { options, hasStoredSecret, setHasSecret, error: serviceError, setError: setServiceError, isBuiltin, defaultModel } = useTranslatorEngines(provider, true, 0, settings.customBaseUrl);
  const enabledOptions = filterEnabledProviderOptions(options, settings);
  const optionalLocalSecret = provider === "custom" && isLoopbackCustomBaseUrl(settings.customBaseUrl);
  const fetchKey = `${provider}\0${provider === "custom" ? settings.customBaseUrl.trim() : ""}`;
  const visibleRemoteModels = remoteModels?.key === fetchKey ? remoteModels.list : null;
  const visibleFetchError = fetchModelsError?.key === fetchKey ? fetchModelsError.message : "";
  const clearDraft = () => {
    setSecretDraft("");
    setServiceError("");
  };

  const saveSecret = async () => {
    if (!secretDraft.trim()) return;
    setSavingSecret(true);
    try {
      await saveTranslationSecret(secretDraft, provider);
      onSecretChange?.();
      if (!stillShown()) return;
      setSecretDraft("");
      setHasSecret(true);
      setServiceError("");
      flashSecret(t.translator.secretSaved);
    } catch (failure) { if (stillShown()) setServiceError(errorText(failure)); }
    finally { setSavingSecret(false); }
  };

  const removeSecret = async () => {
    try {
      await deleteTranslationSecret(provider);
      onSecretChange?.();
      if (!stillShown()) return;
      setHasSecret(false);
      setSecretDraft("");
      flashSecret(t.translator.secretDeleted);
    } catch (failure) { if (stillShown()) setServiceError(errorText(failure)); }
  };

  const testSecret = async () => {
    setTestingProvider(provider);
    setServiceError("");
    const reasoningEffort = reasoningEffortFor(settings, provider, settings.models[provider]);
    try {
      if (secretDraft.trim()) {
        await saveTranslationSecret(secretDraft, provider);
        onSecretChange?.();
        if (stillShown()) {
          setSecretDraft("");
          setHasSecret(true);
        }
      }
      await translateText("Hello", "en-zh", {
        provider,
        baseUrl: provider === "custom" ? settings.customBaseUrl.trim() || null : null,
        model: settings.models[provider]?.trim() || null,
        reasoningEffort,
      });
      if (stillShown()) flashSecret(t.translator.testOk);
    } catch (failure) {
      if (stillShown()) setServiceError(reasoningEffort ? t.translator.reasoningEffortFailed(errorText(failure)) : errorText(failure));
    } finally {
      setTestingProvider((current) => (current === provider ? null : current));
    }
  };

  const fetchModels = async () => {
    const requestKey = fetchKey;
    setFetchingModels(true);
    setFetchModelsError(null);
    try {
      if (secretDraft.trim()) {
        await saveTranslationSecret(secretDraft, provider);
        onSecretChange?.();
        if (stillShown()) {
          setSecretDraft("");
          setHasSecret(true);
        }
      }
      const list = await listProviderModels(provider, provider === "custom" ? settings.customBaseUrl.trim() || null : null);
      setRemoteModels({ key: requestKey, list });
    } catch (failure) {
      setRemoteModels((current) => (current?.key === requestKey ? null : current));
      setFetchModelsError({ key: requestKey, message: errorText(failure) });
    } finally {
      setFetchingModels(false);
    }
  };

  const footer = serviceError ? (
    <span className="translation-settings__error" role="alert">{serviceError}</span>
  ) : (
    <SettingsFootnote text={isMacOS ? t.translator.credentialHintMac : t.translator.credentialHint} />
  );

  return (
    <SettingsGroup title={t.settings.translation.serviceTitle} footer={footer}>
      <SettingsRow
        since="off"
        title={t.translator.provider}
        control={
          <SettingsSelect
            value={provider}
            options={enabledOptions}
            ariaLabel={t.translator.provider}
            onChange={(next) => {
              clearDraft();
              setSettings((current) => ({
                ...current,
                provider: next,
                activeCustomProfileId: next === "custom" ? current.activeCustomProfileId : null,
              }));
            }}
          />
        }
      />
      {provider === "custom" && (
        <SettingsRow since="off" title={t.translator.baseUrl} hint={t.translator.baseUrlHint}>
          <SettingsInput type="url" monospace autoComplete="off" aria-label={t.translator.baseUrl} value={settings.customBaseUrl} placeholder="https://example.com/v1" onChange={(event) => { const customBaseUrl = event.currentTarget.value; setSettings((current) => syncActiveCustomProfile({ ...current, customBaseUrl })); }} />
        </SettingsRow>
      )}
      {isBuiltin && (
        <SettingsSecretRow
          since="off"
          title={t.translator.secret}
          description={secretNotice ? <span role="status">{secretNotice}</span> : hasStoredSecret ? t.common.saved : optionalLocalSecret ? t.translator.optionalLocalSecret : undefined}
          value={secretDraft}
          placeholder={hasStoredSecret ? t.translator.replaceSecret : optionalLocalSecret ? t.translator.enterOptionalSecret : t.translator.enterSecret}
          ariaLabel={t.translator.secret}
          hasSecret={hasStoredSecret}
          saving={savingSecret}
          testing={testingSecret}
          saveLabel={t.translator.saveSecret}
          deleteLabel={t.translator.deleteSecret}
          testLabel={testingSecret ? t.translator.testingSecret : t.translator.testSecret}
          onChange={setSecretDraft}
          onSave={() => void saveSecret()}
          onDelete={() => void removeSecret()}
          onTest={hasStoredSecret || optionalLocalSecret || Boolean(secretDraft.trim()) ? () => void testSecret() : undefined}
        />
      )}
      <SettingsRow
        since="off"
        title={t.translator.model}
        description={
          visibleFetchError ? (
            <span role="alert" className="translation-settings__error">{visibleFetchError}</span>
          ) : visibleRemoteModels !== null ? (
            <span role="status">
              {visibleRemoteModels.length > 0 ? t.translator.remoteModelsFound(visibleRemoteModels.length) : t.translator.remoteModelsEmpty}
            </span>
          ) : undefined
        }
      >
        <div className="ai-model-field">
          <div className="ai-model-field__input">
            <SettingsInput monospace autoComplete="off" aria-label={t.translator.model} value={settings.models[provider] ?? ""} placeholder={defaultModel ? t.translator.modelDefault(defaultModel) : t.translator.modelRequired} onChange={(event) => { const model = event.currentTarget.value; setSettings((current) => syncActiveCustomProfile({ ...current, models: { ...current.models, [provider]: model } })); }} />
            {isBuiltin && (
              <SettingsLinkButton disabled={fetchingModels} onClick={() => void fetchModels()}>
                {fetchingModels ? t.translator.fetchingModels : t.translator.fetchModels}
              </SettingsLinkButton>
            )}
          </div>
          {visibleRemoteModels && visibleRemoteModels.length > 0 && (
            <SettingsSelect
              value={visibleRemoteModels.includes(settings.models[provider] ?? "") ? (settings.models[provider] ?? "") : ""}
              options={[{ value: "", label: t.translator.remoteModelsPick }, ...visibleRemoteModels.map((model) => ({ value: model, label: model }))]}
              ariaLabel={t.translator.remoteModelsPick}
              onChange={(picked) => {
                if (!picked) return;
                setSettings((current) => syncActiveCustomProfile({ ...current, models: { ...current.models, [provider]: picked } }));
              }}
            />
          )}
        </div>
      </SettingsRow>
      <SettingsAdvanced>
        <LocalModelDetect
          onPick={(customBaseUrl, model) => {
            clearDraft();
            setSettings((current) => ({
              ...current,
              provider: "custom",
              customBaseUrl,
              models: { ...current.models, custom: model },
              activeCustomProfileId: null,
              disabledProviders: current.disabledProviders.filter((item) => item !== "custom"),
            }));
          }}
        />
        <SettingsRow
          title={t.translator.reasoningEffort}
          hint={t.translator.reasoningEffortHint}
          control={
            <SettingsSelect
              value={reasoningEffortOf(settings, provider, settings.models[provider])}
              options={REASONING_EFFORTS.map((effort) => ({
                value: effort,
                label: t.translator.reasoningEfforts[effort],
              }))}
              ariaLabel={t.translator.reasoningEffort}
              onChange={(effort) => setSettings((current) => syncActiveCustomProfile(withReasoningEffort(current, provider, current.models[provider], effort)))}
            />
          }
        />
        <SettingsToggleRow since="off" title={t.translator.modelImages} hint={t.translator.modelImagesHint} checked={canSeeImages(settings, provider, settings.models[provider])} onChange={(images) => setSettings((current) => syncActiveCustomProfile(withImageModel(current, provider, current.models[provider], images)))} />
        <AiCustomProfilesRow settings={settings} setSettings={setSettings} onApplied={clearDraft} />
        <AiProviderTogglesRow options={options} settings={settings} setSettings={setSettings} onChanged={clearDraft} />
      </SettingsAdvanced>
    </SettingsGroup>
  );
}
