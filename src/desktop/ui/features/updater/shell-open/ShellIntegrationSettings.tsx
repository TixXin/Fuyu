import { useEffect, useRef, useState } from "react";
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
  const previousEnabled = useRef(enabled);

  useEffect(() => {
    const changed = previousEnabled.current !== enabled;
    previousEnabled.current = enabled;
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = (again: boolean) =>
      void getShellIntegrationStatus()
        .then((next) => {
          if (!alive) return;
          setStatus(next);
          if (again && next.supported) timer = setTimeout(() => read(false), REFRESH_AFTER_CHANGE_MS);
        })
        .catch(() => undefined);
    read(changed);
    return () => {
      alive = false;
      if (timer) clearTimeout(timer);
    };
  }, [enabled]);

  if (status && !status.supported) {
    return (
      <SettingsGroup title={text.heading} plain footer={<SettingsFootnote text={text.unsupported} />}>
        {null}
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
