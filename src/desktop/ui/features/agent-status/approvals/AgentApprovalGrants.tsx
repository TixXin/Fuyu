import { useEffect, useState } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useTranslation } from "../../../i18n";
import {
  getPluginApprovalGrants,
  listenPluginApprovalGrantsChanged,
  setPluginApprovalGrant,
  type PluginApprovalGrant,
} from "./api";

export function AgentApprovalGrants() {
  const text = useTranslation().settings.agent.approvalGrants;
  const [grants, setGrants] = useState<PluginApprovalGrant[]>([]);
  const [unsaved, setUnsaved] = useState<PluginApprovalGrant[]>([]);

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    void getPluginApprovalGrants()
      .then((items) => {
        if (live && Array.isArray(items)) setGrants(items);
      })
      .catch(() => undefined);
    void listenPluginApprovalGrantsChanged((items) => {
      if (live && Array.isArray(items)) setGrants(items);
    })
      .then((unlisten) => (live ? (stop = unlisten) : unlisten()))
      .catch(() => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, []);

  const rows = [...grants.filter((grant) => !unsaved.some((item) => item.pluginId === grant.pluginId)), ...unsaved];
  if (rows.length === 0) return null;

  const revoke = (grant: PluginApprovalGrant) => {
    const without = (items: PluginApprovalGrant[]) => items.filter((item) => item.pluginId !== grant.pluginId);
    void setPluginApprovalGrant(grant.pluginId, null)
      .then(() => {
        setGrants(without);
        setUnsaved(without);
      })
      .catch(() => setUnsaved((items) => [...without(items), grant]));
  };

  return (
    <SettingsGroup title={text.title} hint={text.hint}>
      {rows.map((grant) => (
        <SettingsRow
          key={grant.pluginId}
          searchable={false}
          className="agent-approval-grant"
          title={grant.pluginId}
          description={
            unsaved.includes(grant)
              ? text.revokeUnsaved
              : grant.level === "allow-session-and-deny"
                ? text.allowSessionAndDeny
                : grant.level === "allow-and-deny"
                  ? text.allowAndDeny
                  : text.denyOnly
          }
          control={
            <button
              className="settings-button"
              type="button"
              data-action="revoke-approval-grant"
              data-plugin-id={grant.pluginId}
              aria-label={`${text.revoke} · ${grant.pluginId}`}
              onClick={() => revoke(grant)}
            >
              {text.revoke}
            </button>
          }
        />
      ))}
    </SettingsGroup>
  );
}
