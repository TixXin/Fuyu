import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import {
  getActivePointerWatchers,
  getPluginPointerAudit,
  getPluginPointerGrants,
  listenActivePointerWatchersChanged,
  listenPluginPointerGrantsChanged,
  revokePluginPointerGrants,
  setPluginPointerGrant,
  type ActivePointerWatcher,
  type PluginPointerGrant,
  type PointerAuditEntry,
  type PointerScope,
} from "../../features/plugin-kernel/api";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

const ALL_SCOPES: readonly PointerScope[] = ["region", "global"];

export function PluginPointerGrantGroup({ plugin, title }: { plugin: PluginStatus; title: string }) {
  const copy = useTranslation().settings.pluginHost.pointerGrant;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const [grant, setGrant] = useState<PluginPointerGrant | null>(null);
  const [watcher, setWatcher] = useState<ActivePointerWatcher | null>(null);
  const [audit, setAudit] = useState<PointerAuditEntry[]>([]);
  const [pendingScope, setPendingScope] = useState<PointerScope | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const permissions = plugin.permissions ?? [];
  const declaredScopes = ALL_SCOPES.filter((scope) => permissions.includes(`pointer:${scope}`));
  const grantedSet = new Set<PointerScope>(grant?.scopes ?? []);
  const visibleScopes = ALL_SCOPES.filter((scope) => declaredScopes.includes(scope) || grantedSet.has(scope));

  useEffect(() => {
    let live = true;
    let stopGrants: (() => void) | undefined;
    let stopWatchers: (() => void) | undefined;
    const pickGrant = (items: PluginPointerGrant[]) => items.find((item) => item.pluginId === plugin.id) ?? null;
    const pickWatcher = (items: ActivePointerWatcher[]) => items.find((item) => item.pluginId === plugin.id) ?? null;

    void getPluginPointerGrants()
      .then((items) => {
        if (live && Array.isArray(items)) setGrant(pickGrant(items));
      })
      .catch(() => undefined);
    void getActivePointerWatchers()
      .then((items) => {
        if (live && Array.isArray(items)) setWatcher(pickWatcher(items));
      })
      .catch(() => undefined);
    void getPluginPointerAudit()
      .then((items) => {
        if (live && Array.isArray(items)) {
          setAudit(items.filter((entry) => entry.pluginId === plugin.id).slice(0, 5));
        }
      })
      .catch(() => undefined);
    void listenPluginPointerGrantsChanged((items) => {
      if (live && Array.isArray(items)) setGrant(pickGrant(items));
    })
      .then((unlisten) => (live ? (stopGrants = unlisten) : unlisten()))
      .catch(() => undefined);
    void listenActivePointerWatchersChanged((items) => {
      if (live && Array.isArray(items)) setWatcher(pickWatcher(items));
    })
      .then((unlisten) => (live ? (stopWatchers = unlisten) : unlisten()))
      .catch(() => undefined);

    return () => {
      live = false;
      stopGrants?.();
      stopWatchers?.();
    };
  }, [plugin.id]);

  if (visibleScopes.length === 0) return null;

  const applyScope = (scope: PointerScope, granted: boolean) => {
    setBusy(true);
    setError(null);
    void setPluginPointerGrant(plugin.id, scope, granted)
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
    void revokePluginPointerGrants(plugin.id)
      .then(() => setGrant(null))
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const pendingCopy = pendingScope ? copy.scopes[pendingScope] : null;

  return (
    <section className="plugin-panel__rules-group" data-plugin-pointer-grant={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">
          {copy.heading}
          {watcher ? <span className="plugin-panel__pill"> {copy.activeBadge}</span> : null}
        </h4>
        {grantedSet.size > 0 ? (
          <button
            className="plugin-btn plugin-btn--sm plugin-btn--danger"
            type="button"
            data-action="revoke-all-pointer-grants"
            disabled={busy}
            onClick={revokeAll}
          >
            {copy.revokeAll}
          </button>
        ) : null}
      </div>

      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}

      <div className="plugin-panel__schema-list">
        {visibleScopes.map((scope) => {
          const isGranted = grantedSet.has(scope);
          const isDeclared = declaredScopes.includes(scope);
          const scopeCopy = copy.scopes[scope];
          return (
            <div className="plugin-panel__schema-row" key={scope} data-pointer-scope-row={scope}>
              <div className="plugin-panel__schema-copy">
                <span className="plugin-panel__schema-label">
                  {scopeCopy.title}
                  {" "}
                  <span className="plugin-panel__pill" data-pointer-grant-status={isGranted ? "granted" : "none"}>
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
                    data-action={`revoke-pointer-${scope}`}
                    disabled={busy}
                    onClick={() => applyScope(scope, false)}
                  >
                    {copy.revoke}
                  </button>
                ) : isDeclared ? (
                  <button
                    className="plugin-btn plugin-btn--sm"
                    type="button"
                    data-action={`grant-pointer-${scope}`}
                    disabled={busy}
                    onClick={() => setPendingScope(scope)}
                  >
                    {copy.grant}
                  </button>
                ) : null}
              </div>
            </div>
          );
        })}
      </div>

      <div className="plugin-panel__subhead">
        <h5 className="plugin-panel__subheading">{copy.auditHeading}</h5>
      </div>
      {audit.length === 0 ? (
        <p className="plugin-panel__schema-desc">{copy.auditEmpty}</p>
      ) : (
        <ul className="plugin-panel__audit-list">
          {audit.map((entry, idx) => (
            <li key={`${entry.at}-${entry.action}-${idx}`} className="plugin-panel__schema-desc">
              {new Date(entry.at).toLocaleTimeString(locale)} · {copy.scopes[entry.scope].title} · {entry.action} · {copy.outcomes[entry.outcome]}
            </li>
          ))}
        </ul>
      )}

      {pendingScope && pendingCopy
        ? createPortal(
            <div className="plugin-modal-backdrop" role="presentation" onClick={() => !busy && setPendingScope(null)}>
              <div
                className="plugin-modal"
                role="dialog"
                aria-modal="true"
                aria-label={copy.modalTitle(title, pendingCopy.title)}
                onClick={(event) => event.stopPropagation()}
              >
                <div className="plugin-modal__header">
                  <div className="plugin-modal__title-wrap">
                    <ShieldAlert size={16} strokeWidth={2} aria-hidden="true" />
                    <h3 className="plugin-modal__title">{copy.modalTitle(title, pendingCopy.title)}</h3>
                  </div>
                  <button
                    className="plugin-modal__close"
                    type="button"
                    aria-label={copy.cancel}
                    disabled={busy}
                    onClick={() => setPendingScope(null)}
                  >
                    <X size={14} strokeWidth={2} aria-hidden="true" />
                  </button>
                </div>
                <div className="plugin-modal__body">
                  <p className="plugin-callout plugin-callout--warn">{copy.riskWarning}</p>
                  <p className="plugin-panel__schema-desc">{pendingCopy.description}</p>
                </div>
                <div className="plugin-modal__footer">
                  <button
                    className="plugin-btn plugin-btn--sm"
                    type="button"
                    disabled={busy}
                    onClick={() => setPendingScope(null)}
                  >
                    {copy.cancel}
                  </button>
                  <button
                    className="plugin-btn plugin-btn--sm plugin-btn--primary"
                    type="button"
                    data-action="confirm-pointer-grant"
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
