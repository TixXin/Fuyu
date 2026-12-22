import { useState } from "react";
import { setPluginTrusted } from "../../features/plugin-kernel/api";
import { useErrorText, useTranslation } from "../../i18n";
import type { InstalledEntry, PluginTrust } from "./pluginEntries";

export function PluginTrustNote({ entry, trust, stale }: { entry: InstalledEntry; trust: PluginTrust; stale: boolean }) {
  const text = useTranslation().settings.pluginHost.page.detail.trust;
  const errorText = useErrorText();
  const restricted = trust === "restricted";
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const change = () => {
    setBusy(true);
    setError(null);
    setPluginTrusted(entry.id, restricted)
      .catch((reason: unknown) => setError(errorText(reason)))
      .finally(() => setBusy(false));
  };
  return (
    <div className={`plugin-callout${restricted ? "" : " plugin-callout--bad"}`} data-trust={restricted ? "restricted" : "trusted"}>
      <p>{restricted ? text.restrictedNote : text.trustedNote}</p>
      <div className="plugin-detail__buttons">
        <button className="plugin-btn plugin-btn--sm" type="button" data-action={restricted ? "trust" : "untrust"} disabled={busy || stale} onClick={change}>{restricted ? text.trust : text.untrust}</button>
      </div>
      {error ? <p data-trust-error>{error}</p> : null}
    </div>
  );
}
