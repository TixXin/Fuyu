import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import {
  getPluginSystemAudit,
  getPluginSystemGrants,
  listenPluginSystemGrantsChanged,
  revokePluginSystemGrants,
  setPluginSystemGrant,
  type PluginSystemGrant,
  type SystemControlAuditEntry,
  type SystemControlScope,
} from "../../features/plugin-kernel/api";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

const ALL_SCOPES: readonly SystemControlScope[] = ["audio", "display", "power", "apps", "radio", "computer", "input", "windows-read", "windows-write"];
const SCOPE_PERMISSIONS: Partial<Record<SystemControlScope, string>> = { computer: "computer:control", input: "input:simulate", "windows-read": "windows:read", "windows-write": "windows:write" };
const scopePermission = (scope: SystemControlScope) => SCOPE_PERMISSIONS[scope] ?? `system:${scope}`;

export function PluginSystemGrantGroup({ plugin, title }: { plugin: PluginStatus; title: string }) {
  const copy = useTranslation().settings.pluginHost.systemGrant;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const [grant, setGrant] = useState<PluginSystemGrant | null>(null);
  const [audit, setAudit] = useState<SystemControlAuditEntry[]>([]);
  const [pendingScope, setPendingScope] = useState<SystemControlScope | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const permissions = plugin.permissions ?? [];
  const declaresRead = permissions.includes("system:read") || permissions.includes("computer:read");
  const declaredScopes = ALL_SCOPES.filter((scope) => permissions.includes(scopePermission(scope)));
  const grantedSet = new Set<SystemControlScope>(grant?.scopes ?? []);
  const visibleScopes = ALL_SCOPES.filter((scope) => declaredScopes.includes(scope) || grantedSet.has(scope));

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    const pick = (items: PluginSystemGrant[]) => items.find((item) => item.pluginId === plugin.id) ?? null;
    void getPluginSystemGrants()
      .then((items) => {
        if (live && Array.isArray(items)) setGrant(pick(items));
      })
      .catch(() => undefined);
    void getPluginSystemAudit()
      .then((items) => {
        if (live && Array.isArray(items)) {
          setAudit(items.filter((entry) => entry.pluginId === plugin.id).slice(0, 5));
        }
      })
      .catch(() => undefined);
    void listenPluginSystemGrantsChanged((items) => {
      if (live && Array.isArray(items)) setGrant(pick(items));
    })
      .then((unlisten) => (live ? (stop = unlisten) : unlisten()))
      .catch(() => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, [plugin.id]);

  if (!declaresRead && visibleScopes.length === 0) return null;

  const applyScope = (scope: SystemControlScope, granted: boolean) => {
    setBusy(true);
    setError(null);
    void setPluginSystemGrant(plugin.id, scope, granted)
      .then((updated) => {
        setGrant(updated ?? null);
        setPendingScope(null);
      })
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const revokeAll = () => {
    setBusy(true);
    setError(null);
    void revokePluginSystemGrants(plugin.id)
      .then(() => setGrant(null))
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const pendingCopy = pendingScope ? copy.scopes[pendingScope] : null;

  return (
    <section className="plugin-panel__rules-group" data-plugin-system-grant={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">{copy.heading}</h4>
        {grantedSet.size > 0 ? (
          <button
            className="plugin-btn plugin-btn--sm plugin-btn--danger"
            type="button"
            data-action="revoke-all-system-grants"
            disabled={busy}
            onClick={revokeAll}
          >
            {copy.revokeAll}
          </button>
        ) : null}
      </div>

      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}

      {declaresRead && visibleScopes.length === 0 ? <p className="plugin-callout">{copy.readOnly}</p> : null}

      {visibleScopes.length > 0 ? (
        <div className="plugin-panel__schema-list">
          {visibleScopes.map((scope) => {
            const isGranted = grantedSet.has(scope);
            const isDeclared = declaredScopes.includes(scope);
            const scopeCopy = copy.scopes[scope];
            return (
              <div className="plugin-panel__schema-row" key={scope} data-system-scope-row={scope}>
                <div className="plugin-panel__schema-copy">
                  <span className="plugin-panel__schema-label">
                    {scopeCopy.title}
                    {" "}
                    <span className="plugin-panel__pill" data-system-grant-status={isGranted ? "granted" : "none"}>
                      {isGranted ? copy.granted : copy.notGranted}
                    </span>
                  </span>
                  <span className="plugin-panel__schema-desc">{scopeCopy.description}</span>
                </div>
                <div className="plugin-detail__buttons">
                  {isGranted ? (
                    <button
                      className="plugin-btn plugin-btn--sm plugin-btn--danger"
                      type="button"
                      data-action={`revoke-system-${scope}`}
                      disabled={busy}
                      onClick={() => applyScope(scope, false)}
                    >
                      {copy.revoke}
                    </button>
                  ) : isDeclared ? (
                    <button
                      className="plugin-btn plugin-btn--sm"
                      type="button"
                      data-action={`grant-system-${scope}`}
                      disabled={busy}
                      onClick={() => {
                        setError(null);
                        setPendingScope(scope);
                      }}
                    >
                      {copy.grant}
                    </button>
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>
      ) : null}

      {audit.length > 0 ? (
        <div className="plugin-panel__schema-list" data-system-audit-list>
          <p className="plugin-foot">{copy.auditHeading}</p>
          {audit.map((entry, idx) => (
            <div className="plugin-panel__schema-row" key={`${entry.at}-${entry.action}-${idx}`}>
              <div className="plugin-panel__schema-copy">
                <span className="plugin-panel__schema-label">{`${entry.action}${entry.target ? ` · ${entry.target}` : ""} (${scopePermission(entry.scope)})`}</span>
                <span className="plugin-panel__schema-desc">
                  {`${copy.outcomes[entry.outcome]} · ${new Date(entry.at).toLocaleTimeString(locale === "en" ? "en" : "zh-CN")}`}
                </span>
              </div>
            </div>
          ))}
        </div>
      ) : null}

      {pendingScope && pendingCopy
        ? createPortal(
            <div className="plugin-dialog__backdrop" onMouseDown={(event) => event.target === event.currentTarget && !busy && setPendingScope(null)}>
              <div
                className="plugin-dialog"
                role="dialog"
                aria-modal="true"
                aria-label={copy.modalTitle(title, pendingCopy.title)}
                data-system-grant-modal={`${plugin.id}:${pendingScope}`}
              >
                <div className="plugin-dialog__head">
                  <div className="plugin-dialog__heading">
                    <span className="plugin-dialog__title">{copy.modalTitle(title, pendingCopy.title)}</span>
                    <span className="plugin-dialog__sub">{plugin.id}</span>
                  </div>
                  <div className="plugin-dialog__head-actions">
                    <button className="plugin-icon-btn" type="button" aria-label={copy.cancel} disabled={busy} onClick={() => setPendingScope(null)}>
                      <X size={15} strokeWidth={2.2} aria-hidden="true" />
                    </button>
                  </div>
                </div>
                <div className="plugin-dialog__body">
                  <p className="plugin-callout plugin-callout--warn" data-system-risk-warning>
                    <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
                    <span>{copy.riskWarning}</span>
                  </p>
                  <p className="plugin-callout">{pendingCopy.description}</p>
                </div>
                <div className="plugin-dialog__foot">
                  <span className="plugin-dialog__grow" />
                  <button className="plugin-btn plugin-btn--sm" type="button" disabled={busy} onClick={() => setPendingScope(null)}>
                    {copy.cancel}
                  </button>
                  <button
                    className="plugin-btn plugin-btn--sm plugin-btn--primary"
                    type="button"
                    data-action="confirm-system-grant"
                    disabled={busy}
                    onClick={() => applyScope(pendingScope, true)}
                  >
                    {copy.confirm}
                  </button>
                </div>
              </div>
            </div>,
            document.body,
          )
        : null}
    </section>
  );
}
