import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import {
  getPluginDesktopWidgetGrants,
  listenPluginDesktopWidgetGrantsChanged,
  setPluginDesktopWidgetGrant,
  type PluginDesktopWidgetGrant,
} from "../../features/plugin-kernel/desktop-widgets-grants/api";
import { useErrorText, useTranslation } from "../../i18n";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

export function PluginDesktopWidgetsGrantGroup({
  plugin,
  title,
  declared,
}: {
  plugin: PluginStatus;
  title: string;
  declared: boolean;
}) {
  const copy = useTranslation().settings.pluginHost.desktopWidgetsGrant;
  const errorText = useErrorText();
  const [grant, setGrant] = useState<PluginDesktopWidgetGrant | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    const pick = (items: PluginDesktopWidgetGrant[]) => items.find((item) => item.pluginId === plugin.id) ?? null;
    void getPluginDesktopWidgetGrants()
      .then((items) => {
        if (live && Array.isArray(items)) setGrant(pick(items));
      })
      .catch(() => undefined);
    void listenPluginDesktopWidgetGrantsChanged((items) => {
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
    void setPluginDesktopWidgetGrant(plugin.id, granted)
      .then((updated) => {
        setGrant(updated ?? null);
        setConfirming(false);
      })
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  return (
    <section className="plugin-panel__rules-group" data-plugin-desktop-widgets-grant={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">
          {copy.heading}
          <span className="plugin-panel__pill"> {copy.experimental}</span>
        </h4>
      </div>

      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}

      <div className="plugin-panel__schema-list">
        <div className="plugin-panel__schema-row" data-desktop-widgets-grant-row>
          <div className="plugin-panel__schema-copy">
            <span className="plugin-panel__schema-label">
              {copy.title}{" "}
              <span className="plugin-panel__pill" data-desktop-widgets-grant-status={grant ? "granted" : "none"}>
                {grant ? copy.granted : copy.notGranted}
              </span>
            </span>
            <span className="plugin-panel__schema-desc">{copy.description}</span>
          </div>
          <div className="plugin-detail__buttons">
            {grant ? (
              <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action="revoke-desktop-widgets" disabled={busy} onClick={() => apply(false)}>
                {copy.revoke}
              </button>
            ) : (
              <button className="plugin-btn plugin-btn--sm" type="button" data-action="grant-desktop-widgets" disabled={busy} onClick={() => setConfirming(true)}>
                {copy.grant}
              </button>
            )}
          </div>
        </div>
      </div>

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
                  <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-action="confirm-desktop-widgets-grant" disabled={busy} onClick={() => apply(true)}>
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
