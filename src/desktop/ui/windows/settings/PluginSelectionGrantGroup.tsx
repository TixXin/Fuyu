import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import {
  getPluginSelectionAudit,
  getPluginSelectionGrants,
  listenPluginSelectionGrantsChanged,
  setPluginSelectionGrant,
  type PluginSelectionGrant,
  type SelectionAuditEntry,
} from "../../features/plugin-kernel/selection/api";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

const PERMISSION = "selection:read";

export function PluginSelectionGrantGroup({ plugin, title }: { plugin: PluginStatus; title: string }) {
  const copy = useTranslation().settings.pluginHost.selectionGrant;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const [grant, setGrant] = useState<PluginSelectionGrant | null>(null);
  const [audit, setAudit] = useState<SelectionAuditEntry[]>([]);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const declared = (plugin.permissions ?? []).includes(PERMISSION);

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    const pick = (items: PluginSelectionGrant[]) => items.find((item) => item.pluginId === plugin.id) ?? null;
    void getPluginSelectionGrants()
      .then((items) => {
        if (live && Array.isArray(items)) setGrant(pick(items));
      })
      .catch(() => undefined);
    void getPluginSelectionAudit()
      .then((items) => {
        if (live && Array.isArray(items)) setAudit(items.filter((entry) => entry.pluginId === plugin.id).slice(0, 5));
      })
      .catch(() => undefined);
    void listenPluginSelectionGrantsChanged((items) => {
      if (live && Array.isArray(items)) setGrant(pick(items));
    })
      .then((unlisten) => (live ? (stop = unlisten) : unlisten()))
      .catch(() => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, [plugin.id]);

  if (!declared && !grant) return null;

  const apply = (granted: boolean) => {
    setBusy(true);
    setError(null);
    void setPluginSelectionGrant(plugin.id, granted)
      .then((updated) => {
        setGrant(updated ?? null);
        setConfirming(false);
      })
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const describe = (entry: SelectionAuditEntry) =>
    [
      new Date(entry.at).toLocaleTimeString(locale),
      entry.app,
      entry.source ? copy.sources[entry.source] : null,
      copy.outcomes[entry.outcome],
    ]
      .filter(Boolean)
      .join(" · ");

  return (
    <section className="plugin-panel__rules-group" data-plugin-selection-grant={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">
          {copy.heading}
          <span className="plugin-panel__pill"> {copy.experimental}</span>
        </h4>
      </div>

      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}

      <div className="plugin-panel__schema-list">
        <div className="plugin-panel__schema-row" data-selection-grant-row>
          <div className="plugin-panel__schema-copy">
            <span className="plugin-panel__schema-label">
              {copy.title}{" "}
              <span className="plugin-panel__pill" data-selection-grant-status={grant ? "granted" : "none"}>
                {grant ? copy.granted : copy.notGranted}
              </span>
            </span>
            <span className="plugin-panel__schema-desc">{copy.description}</span>
          </div>
          <div className="plugin-detail__buttons">
            {grant ? (
              <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action="revoke-selection" disabled={busy} onClick={() => apply(false)}>
                {copy.revoke}
              </button>
            ) : (
              <button className="plugin-btn plugin-btn--sm" type="button" data-action="grant-selection" disabled={busy} onClick={() => setConfirming(true)}>
                {copy.grant}
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="plugin-panel__subhead">
        <h5 className="plugin-panel__subheading">{copy.auditHeading}</h5>
      </div>
      {audit.length === 0 ? (
        <p className="plugin-panel__schema-desc">{copy.auditEmpty}</p>
      ) : (
        <ul className="plugin-panel__audit-list">
          {audit.map((entry, idx) => (
            <li key={`${entry.at}-${idx}`} className="plugin-panel__schema-desc">
              {describe(entry)}
            </li>
          ))}
        </ul>
      )}

      {confirming
        ? createPortal(
            <div className="plugin-modal-backdrop" role="presentation" onClick={() => !busy && setConfirming(false)}>
              <div className="plugin-modal" role="dialog" aria-modal="true" aria-label={copy.modalTitle(title)} onClick={(event) => event.stopPropagation()}>
                <div className="plugin-modal__header">
                  <div className="plugin-modal__title-wrap">
                    <ShieldAlert size={16} strokeWidth={2} aria-hidden="true" />
                    <h3 className="plugin-modal__title">{copy.modalTitle(title)}</h3>
                  </div>
                  <button className="plugin-modal__close" type="button" aria-label={copy.cancel} disabled={busy} onClick={() => setConfirming(false)}>
                    <X size={14} strokeWidth={2} aria-hidden="true" />
                  </button>
                </div>
                <div className="plugin-modal__body">
                  <p className="plugin-callout plugin-callout--warn">{copy.riskWarning}</p>
                  <p className="plugin-panel__schema-desc">{copy.description}</p>
                </div>
                <div className="plugin-modal__footer">
                  <button className="plugin-btn plugin-btn--sm" type="button" disabled={busy} onClick={() => setConfirming(false)}>
                    {copy.cancel}
                  </button>
                  <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-action="confirm-selection-grant" disabled={busy} onClick={() => apply(true)}>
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
