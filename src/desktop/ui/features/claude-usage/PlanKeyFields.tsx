import { useEffect, useState } from "react";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { useErrorText, useTranslation } from "../../i18n";
import { getPlanKey, getPlanUsage, hasPlanConfigKey, setPlanKey, type GlmPlatform, type PlanProvider } from "./api";
import type { UsageProvider } from "./usageRing";
import "./PlanKeyFields.css";

type PlanUsageProvider = UsageProvider & { id: PlanProvider };

export const isPlan = (provider: UsageProvider): provider is PlanUsageProvider => provider.id === "glm" || provider.id === "kimi";

export function PlanKeyField({ provider }: { provider: PlanUsageProvider }) {
  const t = useTranslation();
  const text = t.claudeUsage.keys;
  const planErrors = t.claudeUsage.planErrors;
  const errorText = useErrorText();
  const [saved, setSaved] = useState<boolean | null>(null);
  const [platform, setPlatform] = useState<GlmPlatform>("bigmodel");
  const [savedPlatform, setSavedPlatform] = useState<GlmPlatform | null>(null);
  const [fromConfig, setFromConfig] = useState(false);
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [checked, setChecked] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const isGlm = provider.id === "glm";

  useEffect(() => {
    let cancelled = false;
    getPlanKey(provider.id)
      .then((state) => {
        if (cancelled) return;
        setSaved(state.saved);
        setSavedPlatform(state.platform);
        if (state.platform) setPlatform(state.platform);
      })
      .catch((failure: unknown) => !cancelled && setError(errorText(failure)));
    hasPlanConfigKey(provider.id)
      .then((found) => !cancelled && setFromConfig(found))
      .catch(() => !cancelled && setFromConfig(false));
    return () => {
      cancelled = true;
    };
  }, [provider.id, errorText]);

  const check = () =>
    getPlanUsage(provider.id, true)
      .then((usage) => {
        const kind = usage.error?.kind;
        setChecked(kind ? text.checkFailed(planErrors[kind], isGlm && (kind === "loginRequired" || kind === "forbidden")) : text.checked);
      })
      .catch(() => setChecked(null));

  const save = (key: string, nextPlatform: GlmPlatform | null) => {
    setSaving(true);
    setError(null);
    setChecked(null);
    setPlanKey(provider.id, key, nextPlatform)
      .then((has) => {
        setSaved(has);
        setDraft("");
        setSavedPlatform(has ? nextPlatform : null);
        return has ? check() : undefined;
      })
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setSaving(false));
  };
  const chosen = isGlm ? platform : null;
  const ready = Boolean(draft.trim()) || (isGlm && Boolean(saved) && platform !== savedPlatform);
  const label = text.label(provider.name);
  const status = error ?? checked ?? (saved === null ? undefined : saved ? text.saved : fromConfig ? text.fromConfig : text.notSaved);

  return (
    <SettingsRow
      indent
      searchable={false}
      title={label}
      description={status ? <span role="status" data-plan-key-status={provider.id}>{status}</span> : undefined}
      control={
        <>
          <SettingsLinkButton disabled={saving || !ready} onClick={() => save(draft, chosen)}>{text.save}</SettingsLinkButton>
          {saved ? <SettingsLinkButton tone="danger" disabled={saving} onClick={() => save("", null)}>{text.clear}</SettingsLinkButton> : null}
        </>
      }
    >
      <div className="plan-key__inputs">
        {isGlm ? (
          <SettingsSelect
            value={platform}
            ariaLabel={text.platform}
            disabled={saving}
            options={[
              { value: "bigmodel", label: text.bigmodel },
              { value: "zai", label: text.zai },
            ]}
            onChange={setPlatform}
          />
        ) : null}
        <SettingsInput
          type="password"
          autoComplete="off"
          aria-label={label}
          data-plan-key={provider.id}
          placeholder={saved ? text.savedPlaceholder : fromConfig ? text.configPlaceholder : text.emptyPlaceholder}
          value={draft}
          disabled={saving}
          onChange={(event) => setDraft(event.currentTarget.value)}
          onKeyDown={(event) => event.key === "Enter" && ready && save(draft, chosen)}
        />
      </div>
    </SettingsRow>
  );
}
