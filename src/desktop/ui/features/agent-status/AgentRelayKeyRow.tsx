import { useEffect, useState } from "react";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useErrorText, useTranslation } from "../../i18n";
import { getRelayKey, setRelayKey, type RelayProvider } from "./api";
import { USAGE_SOURCE_LABELS } from "./usage";

export function AgentRelayKeyRow({ provider }: { provider: RelayProvider }) {
  const text = useTranslation().settings.agent.cost;
  const errorText = useErrorText();
  const [saved, setSaved] = useState<boolean | null>(null);
  const [hasRefresh, setHasRefresh] = useState(false);
  const [url, setUrl] = useState("");
  const [draft, setDraft] = useState("");
  const [refreshDraft, setRefreshDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const needsUrl = provider === "newapi" || provider === "sub2api";
  const supportsRefresh = provider === "sub2api";
  const name = USAGE_SOURCE_LABELS[provider];

  useEffect(() => {
    let cancelled = false;
    getRelayKey(provider)
      .then((state) => {
        if (cancelled) return;
        setSaved(state.saved);
        setHasRefresh(Boolean(state.hasRefresh));
        setUrl(state.url ?? "");
      })
      .catch((failure: unknown) => !cancelled && setError(errorText(failure)));
    return () => {
      cancelled = true;
    };
  }, [provider, errorText]);

  const save = (key: string) => {
    setSaving(true);
    setError(null);
    const refresh = supportsRefresh && key.trim() ? refreshDraft.trim() || null : null;
    setRelayKey(provider, key, needsUrl ? url : null, refresh)
      .then((has) => {
        setSaved(has);
        if (!has) setHasRefresh(false);
        else if (refresh) setHasRefresh(true);
        setDraft("");
        setRefreshDraft("");
      })
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setSaving(false));
  };
  const ready = Boolean(draft.trim()) && (!needsUrl || Boolean(url.trim()));
  const label = text.keyLabel(name);
  const status = error ?? (saved === null ? undefined : saved ? text.saved : text.notSaved);

  return (
    <SettingsRow
      indent
      searchable={false}
      title={label}
      description={status ? <span role="status" data-relay-key-status={provider}>{status}</span> : undefined}
      control={
        <>
          <SettingsLinkButton disabled={saving || !ready} onClick={() => save(draft)}>{text.save}</SettingsLinkButton>
          {saved ? <SettingsLinkButton tone="danger" disabled={saving} onClick={() => save("")}>{text.clear}</SettingsLinkButton> : null}
        </>
      }
    >
      <div className="agent-cost__inputs">
        {needsUrl ? (
          <SettingsInput
            type="url"
            monospace
            autoComplete="off"
            aria-label={text.urlLabel(name)}
            placeholder="https://api.example.com"
            value={url}
            disabled={saving}
            onChange={(event) => setUrl(event.currentTarget.value)}
          />
        ) : null}
        <SettingsInput
          type="password"
          autoComplete="off"
          aria-label={label}
          data-relay-key={provider}
          placeholder={saved ? text.savedPlaceholder : text.emptyPlaceholder}
          value={draft}
          disabled={saving}
          onChange={(event) => setDraft(event.currentTarget.value)}
          onKeyDown={(event) => event.key === "Enter" && ready && save(draft)}
        />
        {supportsRefresh ? (
          <SettingsInput
            type="password"
            autoComplete="off"
            aria-label={text.refreshLabel(name)}
            data-relay-refresh={provider}
            placeholder={hasRefresh ? text.refreshSavedPlaceholder : text.refreshPlaceholder}
            value={refreshDraft}
            disabled={saving}
            onChange={(event) => setRefreshDraft(event.currentTarget.value)}
            onKeyDown={(event) => event.key === "Enter" && ready && save(draft)}
          />
        ) : null}
      </div>
    </SettingsRow>
  );
}
