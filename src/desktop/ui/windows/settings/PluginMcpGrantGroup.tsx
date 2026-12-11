import { useEffect, useState } from "react";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { getMcpAudit, getMcpServers, revokeMcpServerGrants, setMcpServerGrant, type McpAuditEntry, type McpServerView } from "../../features/ai-services/mcp/api";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

const PERMISSION = "mcp:client";

export function PluginMcpGrantGroup({ plugin }: { plugin: PluginStatus }) {
  const copy = useTranslation().settings.pluginHost.mcpGrant;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const [servers, setServers] = useState<McpServerView[] | null>(null);
  const [audit, setAudit] = useState<McpAuditEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const declared = (plugin.permissions ?? []).includes(PERMISSION);

  useEffect(() => {
    if (!declared) return;
    let live = true;
    void getMcpServers()
      .then((list) => live && setServers(list))
      .catch((failure: unknown) => live && setError(errorText(failure)));
    void getMcpAudit(plugin.id)
      .then((items) => live && setAudit(items.slice(0, 5)))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [declared, plugin.id, errorText]);

  const granted = (servers ?? []).filter((server) => server.plugins.includes(plugin.id));
  if (!declared && granted.length === 0) return null;

  const apply = (work: Promise<McpServerView[]>) => {
    setBusy(true);
    setError(null);
    void work
      .then(setServers)
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const describe = (entry: McpAuditEntry) => [new Date(entry.at).toLocaleTimeString(locale), entry.serverName, entry.tool, copy.outcomes[entry.outcome]].join(" · ");

  return (
    <section className="plugin-panel__rules-group" data-plugin-mcp-grant={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">{copy.heading}</h4>
        {granted.length ? (
          <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action="revoke-mcp" disabled={busy} onClick={() => apply(revokeMcpServerGrants(plugin.id))}>
            {copy.revokeAll}
          </button>
        ) : null}
      </div>
      <p className="plugin-panel__schema-desc">{copy.hint}</p>
      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}
      {servers && servers.length === 0 ? <p className="plugin-panel__schema-desc">{copy.empty}</p> : null}
      {servers && servers.length > 0 ? (
        <div className="plugin-panel__schema-list">
          {servers.map((server) => (
            <div className="plugin-panel__schema-row" key={server.id} data-mcp-grant-row={server.id}>
              <div className="plugin-panel__schema-copy">
                <span className="plugin-panel__schema-label">{server.name}</span>
                {server.enabled ? null : <span className="plugin-panel__schema-desc">{copy.off}</span>}
              </div>
              <SettingsSwitch
                id={`mcp-grant-${plugin.id}-${server.id}`}
                checked={server.plugins.includes(plugin.id)}
                disabled={busy}
                ariaLabel={copy.toggle(server.name)}
                onChange={(next) => apply(setMcpServerGrant(plugin.id, server.id, next))}
              />
            </div>
          ))}
        </div>
      ) : null}
      <div className="plugin-panel__subhead">
        <h5 className="plugin-panel__subheading">{copy.auditHeading}</h5>
      </div>
      {audit.length === 0 ? (
        <p className="plugin-panel__schema-desc">{copy.auditEmpty}</p>
      ) : (
        <ul className="plugin-panel__audit-list">
          {audit.map((entry, index) => (
            <li key={`${entry.at}-${index}`} className="plugin-panel__schema-desc">
              {describe(entry)}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
