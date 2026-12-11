import { useCallback, useEffect, useState } from "react";
import type { MarketErrorReports } from "@fuyu/plugin-services";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { marketClient } from "./pluginMarketActions";

export function PluginErrorReports() {
  const text = useTranslation().settings.aboutPlugins.errorReports;
  const [state, setState] = useState<MarketErrorReports | null>(null);
  const [address, setAddress] = useState("");
  const [note, setNote] = useState<string | null>(null);

  const apply = useCallback((next: MarketErrorReports) => {
    setState(next);
    setAddress(next.endpoint);
  }, []);

  useEffect(() => {
    let live = true;
    void Promise.resolve()
      .then(() => marketClient.errorReports())
      .then((next) => live && apply(next))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [apply]);

  if (!state) return null;

  const save = (params: { enabled?: boolean; endpoint?: string }, done: string | null) => {
    setNote(null);
    marketClient.setErrorReports(params).then(
      (next) => {
        apply(next);
        setNote(done);
      },
      () => setNote(text.invalid),
    );
  };
  const copy = () => {
    marketClient.exportErrorReports().then(
      ({ text: records }) => navigator.clipboard.writeText(records).then(() => setNote(text.copied), () => setNote(text.copyFailed)),
      () => setNote(text.copyFailed),
    );
  };
  const clear = () => {
    marketClient.clearErrorReports().then(apply, () => undefined);
    setNote(null);
  };

  return (
    <SettingsGroup title={text.title}>
      <SettingsToggleRow title={text.toggle} hint={text.toggleHint} checked={state.enabled} onChange={(enabled) => save({ enabled }, null)} />
      <SettingsRow
        title={text.endpoint}
        hint={text.endpointHint}
        description={note ?? (state.count > 0 ? text.stored(state.count) : text.storedNone)}
        control={
          <>
            <SettingsInput monospace value={address} placeholder={text.endpointPlaceholder} aria-label={text.endpoint} onChange={(event) => setAddress(event.currentTarget.value)} />
            <SettingsLinkButton disabled={address === state.endpoint} onClick={() => save({ endpoint: address }, text.saved)}>{text.save}</SettingsLinkButton>
          </>
        }
      />
      <SettingsRow
        title={text.copy}
        control={
          <>
            <SettingsLinkButton disabled={state.count === 0} onClick={copy}>{text.copy}</SettingsLinkButton>
            <SettingsLinkButton tone="danger" disabled={state.count === 0} onClick={clear}>{text.clear}</SettingsLinkButton>
          </>
        }
      />
    </SettingsGroup>
  );
}
