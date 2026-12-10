import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useErrorText, useTranslation } from "../../../i18n";
import { getInflinkState, installInflink, openLyricsLink, type InflinkState } from "./api";

const INFLINK_URL = "https://github.com/apoint123/InfLink-rs";
const RELEASES_URL = "https://github.com/apoint123/InfLink-rs/releases/latest";
const BETTERNCM_URL = "https://github.com/std-microblock/BetterNCM-Installer/releases/latest";

export function InflinkRow() {
  const text = useTranslation().settings.lyrics.inflink;
  const errorText = useErrorText();
  const [state, setState] = useState<InflinkState | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [justInstalled, setJustInstalled] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    let current = true;
    void getInflinkState(true).then((next) => { if (current) setState(next); }).catch((reason: unknown) => { if (current) setError(errorText(reason)); });
    return () => { current = false; };
  }, [errorText]);

  const open = (url: string) => void openLyricsLink(url).catch(() => {});
  const install = async () => {
    setBusy(true);
    setError(null);
    try {
      setState(await installInflink());
      setJustInstalled(true);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  let description: string | undefined;
  let control = null;
  if (state && !state.betterNcm) {
    description = text.needsBetterNcm;
    control = <SettingsLinkButton onClick={() => open(BETTERNCM_URL)}>{text.getBetterNcm}</SettingsLinkButton>;
  } else if (state) {
    const outdated = state.installed !== null && state.latest !== null && state.installed !== state.latest;
    if (justInstalled) description = text.restart(state.installed ?? "");
    else if (outdated) description = text.updateAvailable(state.installed ?? "", state.latest ?? "");
    else if (state.installed) description = text.installed(state.installed);
    if (!state.installed || outdated) {
      control = (
        <>
          {error && !busy && <SettingsLinkButton onClick={() => open(RELEASES_URL)}>{text.releasePage}</SettingsLinkButton>}
          <SettingsLinkButton disabled={busy} onClick={() => void install()}>
            {busy ? text.installing : state.installed ? text.update : text.install}
          </SettingsLinkButton>
        </>
      );
    } else {
      control = <SettingsLinkButton onClick={() => open(INFLINK_URL)}>{text.about}</SettingsLinkButton>;
    }
  }

  return (
    <SettingsRow
      title={text.title}
      hint={text.hint}
      description={error ? `${description ? `${description} ` : ""}${text.failed(error)}${state?.betterNcm ? ` ${text.manual(`${state.betterNcm}\\plugins`)}` : ""}` : description}
      control={control}
    />
  );
}
