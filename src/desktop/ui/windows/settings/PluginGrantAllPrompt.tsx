import { useState } from "react";
import { X } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { allowPluginNeeds } from "./pluginGrantActions";
import { PluginGrantMarketWarning, PluginGrantNeedList, PluginGrantWarnings } from "./PluginGrantNeedList";
import type { PluginGrantRequest } from "./pluginGrantNeeds";
import { PluginMarketDialog } from "./PluginMarketDialog";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

export function PluginGrantAllPrompt({ requests, onClose }: { requests: readonly PluginGrantRequest[]; onClose: () => void }) {
  const text = useTranslation().settings.pluginHost.grantPrompt;
  const copy = text.bulk;
  const errorText = useErrorText();
  const [waiting, setWaiting] = useState(requests);
  const [skipped, setSkipped] = useState<ReadonlySet<string>>(() => new Set(requests.filter((request) => request.warning).map((request) => request.id)));
  const [failures, setFailures] = useState<ReadonlyMap<string, string>>(new Map());
  const [busy, setBusy] = useState(false);
  const chosen = waiting.filter((request) => !skipped.has(request.id));

  const toggle = (id: string) =>
    setSkipped((current) => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const allow = async () => {
    setBusy(true);
    setFailures(new Map());
    const failed = new Map<string, string>();
    for (const request of chosen) {
      await allowPluginNeeds(request.id, request.needs, request.restart).catch((failure: unknown) => failed.set(request.id, errorText(failure)));
    }
    setBusy(false);
    if (failed.size === 0) return onClose();
    setWaiting((current) => current.filter((request) => skipped.has(request.id) || failed.has(request.id)));
    setFailures(failed);
  };

  return (
    <PluginMarketDialog label={copy.title} size="small" busy={busy} onClose={onClose} data={{ "data-grant-all": String(waiting.length) }}>
      <div className="plugin-dialog__head">
        <div className="plugin-dialog__heading">
          <span className="plugin-dialog__title">{copy.title}</span>
        </div>
        <div className="plugin-dialog__head-actions">
          <button className="plugin-icon-btn" type="button" aria-label={text.later} title={text.later} disabled={busy} onClick={onClose}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="plugin-dialog__body">
        <p className="plugin-callout">{copy.intro}</p>
        {waiting.map((request) => (
          <section key={request.id} className="plugin-grant-all__plugin" data-grant-plugin={request.id}>
            <label className="plugin-check">
              <input type="checkbox" checked={!skipped.has(request.id)} disabled={busy} aria-label={copy.choose(request.title)} onChange={() => toggle(request.id)} />
              <b>{request.title}</b>
            </label>
            {request.warning ? <PluginGrantMarketWarning reasons={request.warning} /> : null}
            <PluginGrantNeedList needs={request.needs} />
            {failures.has(request.id) ? <p className="plugin-panel__error-banner" role="alert">{copy.failed(request.title, failures.get(request.id) ?? "")}</p> : null}
          </section>
        ))}
        <PluginGrantWarnings needs={chosen.flatMap((request) => request.needs)} />
        {busy ? <p className="plugin-callout" role="status">{copy.restarting}</p> : null}
      </div>
      <div className="plugin-dialog__foot">
        <span className="plugin-dialog__grow" />
        <button className="plugin-btn" type="button" data-action="grant-all-later" data-autofocus disabled={busy} onClick={onClose}>{text.later}</button>
        <button className="plugin-btn plugin-btn--primary" type="button" data-action="grant-all-confirm" disabled={busy || chosen.length === 0} onClick={() => void allow()}>
          {copy.confirm(chosen.length)}
        </button>
      </div>
    </PluginMarketDialog>
  );
}
