import { useEffect, useState } from "react";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { getShellIntegrationStatus, type ShellIntegrationStatus } from "./api.ts";
import { useShellIntegrationEnabled } from "./useShellIntegrationEnabled.ts";

const REFRESH_AFTER_CHANGE_MS = 2500;

export function ShellIntegrationSettings() {
  const text = useTranslation().settings.pluginHost.shellOpen;
  const [enabled, setEnabled] = useShellIntegrationEnabled();
  const [status, setStatus] = useState<ShellIntegrationStatus | null>(null);

  useEffect(() => {
    let alive = true;
    const read = () => void getShellIntegrationStatus().then((next) => alive && setStatus(next)).catch(() => undefined);
    read();
    const timer = setTimeout(read, REFRESH_AFTER_CHANGE_MS);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [enabled]);

  if (status && !status.supported) {
    return (
      <SettingsGroup title={text.heading}>
        <SettingsFootnote text={text.unsupported} />
      </SettingsGroup>
    );
  }
  const description = !enabled ? undefined : status && status.extensions.length > 0 ? text.registered(status.extensions.join(", ")) : text.nothingRegistered;
  return (
    <SettingsGroup title={text.heading}>
      <SettingsToggleRow title={text.title} hint={text.hint} description={description} checked={enabled} onChange={setEnabled} />
    </SettingsGroup>
  );
}
