import { useEffect, useState } from "react";
import { getPluginLinkApprovals, listenPluginLinkApprovalsChanged, revokePluginLinkApproval } from "../../features/plugin-kernel/links/api";
import { getPluginNotificationMutes, listenPluginNotificationMutesChanged, setPluginNotificationsEnabled } from "../../features/plugin-kernel/notifications/api";
import { useErrorText, useTranslation } from "../../i18n";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

const PERMISSION = "notifications:show";

function useIdList(load: () => Promise<string[]>, watch: (handler: (ids: string[]) => void) => Promise<() => void>): [string[], (ids: string[]) => void] {
  const [ids, setIds] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    void load()
      .then((items) => live && setIds(items))
      .catch(() => undefined);
    void watch((items) => live && setIds(items))
      .then((unlisten) => (live ? (stop = unlisten) : unlisten()))
      .catch(() => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, [load, watch]);
  return [ids, setIds];
}

export function PluginNotificationsGroup({ plugin }: { plugin: PluginStatus }) {
  const copy = useTranslation().settings.pluginHost.notifications;
  const errorText = useErrorText();
  const [mutes, setMutes] = useIdList(getPluginNotificationMutes, listenPluginNotificationMutesChanged);
  const [approvals, setApprovals] = useIdList(getPluginLinkApprovals, listenPluginLinkApprovalsChanged);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const declared = (plugin.permissions ?? []).includes(PERMISSION);
  const muted = mutes.includes(plugin.id);
  const linked = approvals.includes(plugin.id);
  if (!declared && !muted && !linked) return null;

  const run = (job: () => Promise<string[]>, apply: (ids: string[]) => void) => {
    setBusy(true);
    setError(null);
    void job()
      .then(apply)
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  return (
    <section className="plugin-panel__rules-group" data-plugin-notifications={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">
          {copy.heading}
          <span className="plugin-panel__pill"> {copy.experimental}</span>
        </h4>
      </div>
      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}
      <div className="plugin-panel__schema-list">
        {declared || muted ? (
          <div className="plugin-panel__schema-row" data-notifications-row>
            <div className="plugin-panel__schema-copy">
              <span className="plugin-panel__schema-label">
                {copy.notificationsTitle}{" "}
                <span className="plugin-panel__pill" data-notifications-status={muted ? "off" : "on"}>
                  {muted ? copy.off : copy.on}
                </span>
              </span>
              <span className="plugin-panel__schema-desc">{copy.notificationsDescription}</span>
            </div>
            <div className="plugin-detail__buttons">
              <button
                className={`plugin-btn plugin-btn--sm${muted ? "" : " plugin-btn--danger"}`}
                type="button"
                data-action={muted ? "notifications-on" : "notifications-off"}
                disabled={busy}
                onClick={() => run(() => setPluginNotificationsEnabled(plugin.id, muted), setMutes)}
              >
                {muted ? copy.turnOn : copy.turnOff}
              </button>
            </div>
          </div>
        ) : null}
        {linked ? (
          <div className="plugin-panel__schema-row" data-links-row>
            <div className="plugin-panel__schema-copy">
              <span className="plugin-panel__schema-label">
                {copy.linksTitle} <span className="plugin-panel__pill">{copy.linksAllowed}</span>
              </span>
              <span className="plugin-panel__schema-desc">{copy.linksDescription}</span>
            </div>
            <div className="plugin-detail__buttons">
              <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action="revoke-link" disabled={busy} onClick={() => run(() => revokePluginLinkApproval(plugin.id), setApprovals)}>
                {copy.revoke}
              </button>
            </div>
          </div>
        ) : null}
      </div>
    </section>
  );
}
