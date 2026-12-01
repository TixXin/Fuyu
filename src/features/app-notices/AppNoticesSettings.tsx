import { BellRing } from "lucide-react";
import { useMemo } from "react";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsIconTitle } from "../../components/settings/SettingsIconTitle";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useErrorText, useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { isBuiltinEnabled, setBuiltinConfig, switchBuiltinPlugin } from "../plugin-kernel/builtinSwitches";
import { useBuiltinConfig, useBuiltinPlugins } from "../plugin-kernel/useBuiltinPlugins";
import { requestAppNoticesAccess } from "./api";
import { APPS_KEY, appRows, MAX_SELECTED_APPS, readSelectedApps, toggleApp, writeSelectedApps, type SelectedApp } from "./appNotices.ts";
import { OWNER } from "./plugin/owner.ts";
import { useAppNoticesState } from "./useAppNoticesState";

function switchPlugin(on: boolean) {
  void switchBuiltinPlugin(OWNER, on)
    .then(() => (on ? requestAppNoticesAccess() : undefined))
    .catch((error: unknown) => console.error("Could not switch app notifications", error));
}

function saveApps(apps: readonly SelectedApp[]) {
  void setBuiltinConfig(OWNER, APPS_KEY, writeSelectedApps(apps)).catch((error: unknown) => console.error("Could not save the apps for notifications", error));
}

export function AppNoticesSwitch({ enabled, searchable = true }: { enabled: boolean; searchable?: boolean }) {
  const t = useTranslation().messages.appNotices;
  return (
    <SettingsToggleRow
      searchable={searchable}
      title={<SettingsIconTitle icon={<BellRing size={15} strokeWidth={1.9} />}>{t.enable}</SettingsIconTitle>}
      description={isMacOS ? t.hintMac : t.hint}
      checked={enabled}
      disabled={isMacOS && !enabled}
      onChange={switchPlugin}
    />
  );
}

export function AppNoticesSettings() {
  const t = useTranslation().messages;
  const text = t.appNotices;
  const errorText = useErrorText();
  const enabled = isBuiltinEnabled(useBuiltinPlugins(), OWNER, false);
  const config = useBuiltinConfig(OWNER);
  const selected = useMemo(() => readSelectedApps(config), [config]);
  const { state, busy, grant, openSettings } = useAppNoticesState(enabled);
  const rows = useMemo(() => appRows(selected, state.apps), [selected, state.apps]);
  const recentIds = useMemo(() => new Set(state.apps.map((app) => app.id.toLowerCase())), [state.apps]);
  const full = selected.length >= MAX_SELECTED_APPS;
  const labels: Readonly<Record<string, string>> = t.sourceLabels;
  const asks = state.status === "permissionRequired";
  const denied = state.status === "permissionDenied";

  return (
    <SettingsGroup title={text.title} footer={rows.length > 0 ? <SettingsFootnote text={text.appsHint} /> : undefined}>
      <AppNoticesSwitch enabled={enabled} />
      {enabled && (asks || denied) && (
        <SettingsRow
          searchable={false}
          indent
          title={asks ? text.permissionRequired : text.permissionDenied}
          control={
            <SettingsLinkButton disabled={busy} onClick={asks ? grant : openSettings}>
              {asks ? text.grant : text.openSettings}
            </SettingsLinkButton>
          }
        />
      )}
      {enabled && state.status === "error" && state.error && <SettingsRow searchable={false} indent title={errorText(state.error)} />}
      {enabled && state.status === "waiting" && <SettingsRow searchable={false} indent title={text.waiting} />}
      {enabled && !asks && !denied && rows.length === 0 && state.status !== "waiting" && <SettingsRow searchable={false} indent title={text.empty} />}
      {enabled &&
        rows.map((row) => (
          <SettingsToggleRow
            key={row.id}
            searchable={false}
            indent
            title={row.name}
            description={
              row.coveredBy ? text.coveredBy(labels[row.coveredBy] ?? row.coveredBy)
                : !row.checked && full ? text.limit(MAX_SELECTED_APPS)
                  : row.checked && !recentIds.has(row.id.toLowerCase()) ? text.notSeen
                    : undefined
            }
            checked={row.checked}
            disabled={!row.checked && full}
            onChange={(on) => saveApps(toggleApp(selected, { id: row.id, name: row.name }, on))}
          />
        ))}
    </SettingsGroup>
  );
}
