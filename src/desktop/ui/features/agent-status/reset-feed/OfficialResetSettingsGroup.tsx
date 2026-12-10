import { useEffect, useState } from "react";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { checkOfficialResetFeed, getOfficialResetFeed, type ResetFeedSnapshot } from "./api";
import { RESET_PROVIDER_LABELS } from "./model";
import { OFFICIAL_RESET_INTERVALS, OFFICIAL_RESET_PROVIDERS } from "./storage";
import { useOfficialResetSettings } from "./useOfficialResetSettings";

function formatClock(timestamp: number): string {
  return new Date(timestamp).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

export function OfficialResetSettingsGroup() {
  const t = useTranslation();
  const text = t.settings.agentNotice.officialReset;
  const [settings, setSettings] = useOfficialResetSettings();
  const [snapshot, setSnapshot] = useState<ResetFeedSnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    if (!settings.enabled) return;
    let alive = true;
    void getOfficialResetFeed()
      .then((cached) => {
        if (alive) setSnapshot(cached);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [settings.enabled]);

  const checkNow = async () => {
    setBusy(true);
    setNote(null);
    try {
      const result = await checkOfficialResetFeed(true);
      setSnapshot(result.snapshot);
      if (result.snapshot.error) {
        setNote(text.failed(result.snapshot.error));
      } else if (result.baselineInitialized) {
        setNote(text.baselineReady(result.snapshot.events.length));
      } else {
        setNote(text.checkedOk(result.snapshot.events.length));
      }
    } catch (error) {
      setNote(text.failed(error instanceof Error ? error.message : String(error)));
    } finally {
      setBusy(false);
    }
  };

  const statusLine = note
    ?? (snapshot?.error
      ? text.failed(snapshot.error)
      : snapshot?.lastOkAt
        ? text.lastChecked(formatClock(snapshot.lastOkAt), snapshot.source ?? "allresets.com", snapshot.events.length)
        : text.neverChecked);

  return (
    <SettingsGroup title={text.title} hint={text.hint} footer={<SettingsFootnote text={text.footer} />}>
      <SettingsToggleRow
        title={text.enabled}
        hint={text.enabledHint}
        checked={settings.enabled}
        onChange={(enabled) => setSettings({ ...settings, enabled })}
      />
      <SettingsToggleRow
        title={text.codexOfficialUsage}
        hint={text.codexOfficialUsageHint}
        checked={settings.codexOfficialUsage}
        onChange={(codexOfficialUsage) => setSettings({ ...settings, codexOfficialUsage })}
      />
      {settings.enabled && (
        <>
          {OFFICIAL_RESET_PROVIDERS.map((provider) => (
            <SettingsToggleRow
              key={provider}
              indent
              title={text.providerTitle(RESET_PROVIDER_LABELS[provider])}
              hint={text.providerHints[provider]}
              checked={settings.providers[provider]}
              onChange={(checked) =>
                setSettings({ ...settings, providers: { ...settings.providers, [provider]: checked } })
              }
            />
          ))}
          <SettingsToggleRow
            indent
            title={text.eventCompleted}
            hint={text.eventCompletedHint}
            checked={settings.events.completed}
            onChange={(completed) => setSettings({ ...settings, events: { ...settings.events, completed } })}
          />
          <SettingsToggleRow
            indent
            title={text.eventScheduled}
            hint={text.eventScheduledHint}
            checked={settings.events.scheduled}
            onChange={(scheduled) => setSettings({ ...settings, events: { ...settings.events, scheduled } })}
          />
          <SettingsToggleRow
            indent
            title={text.eventBanked}
            hint={text.eventBankedHint}
            checked={settings.events.banked}
            onChange={(banked) => setSettings({ ...settings, events: { ...settings.events, banked } })}
          />
          <SettingsRow
            indent
            title={text.interval}
            hint={text.intervalHint}
            control={
              <SettingsSelect
                value={String(settings.intervalMinutes)}
                ariaLabel={text.interval}
                options={OFFICIAL_RESET_INTERVALS.map((minutes) => ({
                  value: String(minutes),
                  label: text.intervalValue(minutes),
                }))}
                onChange={(value) => setSettings({ ...settings, intervalMinutes: Number(value) })}
              />
            }
          />
          <SettingsToggleRow
            indent
            title={text.pushImmediately}
            hint={text.pushImmediatelyHint}
            checked={settings.pushImmediately}
            onChange={(pushImmediately) => setSettings({ ...settings, pushImmediately })}
          />
          <SettingsRow
            indent
            searchable={false}
            title={text.checkNow}
            description={statusLine}
            control={
              <SettingsLinkButton disabled={busy} onClick={() => void checkNow()}>
                {busy ? text.checking : text.checkAction}
              </SettingsLinkButton>
            }
          />
        </>
      )}
    </SettingsGroup>
  );
}
