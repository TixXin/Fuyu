import { useEffect, useState } from "react";
import { LoaderCircle, TriangleAlert, X } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { PluginDependentsList } from "./PluginDependentsList";
import type { PluginDependents } from "./pluginDependents";
import type { InstalledEntry } from "./pluginEntries";
import { marketClient } from "./pluginMarketActions";
import { PluginMarketDialog } from "./PluginMarketDialog";
import "./PluginDetailModal.css";

export function PluginDisableConfirmModal({ entry, dependents, onClose }: {
  entry: InstalledEntry;
  dependents: PluginDependents;
  onClose: () => void;
}) {
  const text = useTranslation().settings.pluginHost.page.detail;
  const depText = text.dependents;
  const errorText = useErrorText();
  const stoppableRequired = dependents.required.filter((item) => item.enabled && item.managed);
  const [disableRequired, setDisableRequired] = useState(stoppableRequired.length > 0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setDisableRequired(stoppableRequired.length > 0);
    setError(null);
  }, [entry.id, stoppableRequired.length]);

  const confirm = () => {
    setBusy(true);
    setError(null);
    const targets = disableRequired ? [entry.id, ...stoppableRequired.map((item) => item.id)] : [entry.id];
    void (async () => {
      for (const id of targets) {
        await marketClient.setEnabled({ id, enabled: false });
      }
      onClose();
    })()
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const title = depText.disableTitle(entry.title);
  return (
    <PluginMarketDialog label={title} size="small" busy={busy} onClose={onClose} data={{ "data-disable-confirm": entry.id }}>
      <div className="plugin-dialog__head">
        <div className="plugin-dialog__heading">
          <span className="plugin-dialog__title">{title}</span>
          <span className="plugin-dialog__sub">{entry.id}</span>
        </div>
        <div className="plugin-dialog__head-actions">
          <button className="plugin-icon-btn" type="button" disabled={busy} aria-label={text.close} title={text.close} onClick={onClose}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="plugin-dialog__body">
        <div className="plugin-callout plugin-callout--warn" data-callout="disable-dependents">
          <TriangleAlert size={15} strokeWidth={2.2} aria-hidden="true" />
          <div>
            <b>{depText.disableIntro(entry.title)}</b>
            <PluginDependentsList dependents={dependents} mode="disable" />
          </div>
        </div>
        {stoppableRequired.length > 0 ? (
          <label className="plugin-check" data-disable-required-toggle>
            <input type="checkbox" checked={disableRequired} disabled={busy} onChange={(event) => setDisableRequired(event.currentTarget.checked)} />
            <span>{depText.alsoDisableRequired(stoppableRequired.length)}</span>
          </label>
        ) : null}
        {error ? <p className="plugin-callout plugin-callout--bad" role="alert">{error}</p> : null}
      </div>
      <div className="plugin-dialog__foot">
        <span className="plugin-dialog__grow" />
        <button className="plugin-btn" type="button" disabled={busy} data-autofocus onClick={onClose}>{text.cancel}</button>
        <button className="plugin-btn plugin-btn--danger-solid" type="button" disabled={busy} data-action="confirm-disable-plugin" onClick={confirm}>
          {busy ? <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" /> : null}
          {busy ? depText.disabling : disableRequired && stoppableRequired.length > 0 ? depText.confirmDisableAll : depText.confirmDisable}
        </button>
      </div>
    </PluginMarketDialog>
  );
}
