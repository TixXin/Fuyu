import { useState } from "react";
import { setPluginTrusted } from "../../features/plugin-kernel/api";
import { useErrorText, useTranslation } from "../../i18n";
import type { InstalledEntry, PluginTrust } from "./pluginEntries";

export function PluginTrustNote({ entry, trust, stale }: { entry: InstalledEntry; trust: PluginTrust; stale: boolean }) {
  const text = useTranslation().settings.pluginHost.page.detail.trust;
  const errorText = useErrorText();
  const restricted = trust === "restricted";
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const change = (trusted: boolean) => {
    setBusy(true);
    setError(null);
    setPluginTrusted(entry.id, trusted)
      .then(() => setConfirming(false), (reason: unknown) => setError(errorText(reason)))
      .finally(() => setBusy(false));
  };
  return (
    <div className={`plugin-callout${restricted ? "" : " plugin-callout--bad"}`} data-trust={restricted ? "restricted" : "trusted"}>
      <p>{restricted ? text.restrictedNote : text.trustedNote}</p>
      {confirming ? (
        <div className="plugin-detail__buttons" data-trust-confirm>
          <p>{text.confirmNote}</p>
          <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action="confirm-trust" disabled={busy || stale} onClick={() => change(true)}>{text.confirm}</button>
          <button className="plugin-btn plugin-btn--sm" type="button" data-action="cancel-trust" onClick={() => setConfirming(false)}>{text.cancel}</button>
        </div>
      ) : (
        <div className="plugin-detail__buttons">
          {restricted ? (
            <button className="plugin-btn plugin-btn--sm" type="button" data-action="trust" disabled={stale} onClick={() => setConfirming(true)}>{text.trust}</button>
          ) : (
            <button className="plugin-btn plugin-btn--sm" type="button" data-action="untrust" disabled={busy || stale} onClick={() => change(false)}>{text.untrust}</button>
          )}
        </div>
      )}
      {error ? <p data-trust-error>{error}</p> : null}
    </div>
  );
}
