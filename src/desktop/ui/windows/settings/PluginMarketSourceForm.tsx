import { useState } from "react";
import { KeyRound, LoaderCircle, TriangleAlert } from "lucide-react";
import type { MarketSourceInput, MarketSourceInspection } from "@fuyu/plugin-services";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { useErrorText, useTranslation } from "../../i18n";
import { sourceErrorText } from "./marketSourceErrors";
import { marketClient } from "./pluginMarketActions";
import "./PluginPage.css";
import "./PluginMarket.css";
import "./PluginMarketSources.css";

const EMPTY = { name: "", indexUrl: "", indexPublicKey: "", revokedUrl: "", revocationPublicKey: "" };

function toInput(fields: typeof EMPTY): MarketSourceInput {
  const revoked = fields.revokedUrl.trim() || fields.revocationPublicKey.trim();
  return {
    name: fields.name.trim(),
    indexUrl: fields.indexUrl.trim(),
    indexPublicKey: fields.indexPublicKey.trim(),
    ...(revoked ? { revokedUrl: fields.revokedUrl.trim(), revocationPublicKey: fields.revocationPublicKey.trim() } : {}),
  };
}

export function PluginMarketSourceForm({ onBack, onAdded }: { onBack: () => void; onAdded: () => void }) {
  const text = useTranslation().settings.pluginHost.marketPage.sources;
  const errorText = useErrorText();
  const [fields, setFields] = useState(EMPTY);
  const [inspected, setInspected] = useState<MarketSourceInspection | null>(null);
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const fail = (failure: unknown) => setError(sourceErrorText(failure, text, errorText));
  const set = (key: keyof typeof EMPTY) => (event: { currentTarget: { value: string } }) => {
    const { value } = event.currentTarget;
    setFields((prev) => ({ ...prev, [key]: value }));
  };
  const filled = fields.name.trim() && fields.indexUrl.trim() && fields.indexPublicKey.trim();

  const inspect = () => {
    setBusy(true);
    setError(null);
    void marketClient.inspectSource(toInput(fields)).then(setInspected).catch(fail).finally(() => setBusy(false));
  };
  const add = () => {
    if (!inspected) return;
    setBusy(true);
    setError(null);
    void marketClient.addSource({ ...toInput(fields), confirmKeyId: inspected.index.keyId }).then(onAdded).catch(fail).finally(() => setBusy(false));
  };

  const field = (key: keyof typeof EMPTY, label: string, hint?: string, mono = false) => (
    <label className="market-source__field">
      <span>{label}</span>
      <SettingsInput monospace={mono} value={fields[key]} aria-label={label} onChange={set(key)} />
      {hint ? <small>{hint}</small> : null}
    </label>
  );

  return (
    <>
      <div className="plugin-dialog__body" data-source-step={inspected ? "confirm" : "form"}>
        {inspected ? (
          <>
            <div className="plugin-callout plugin-callout--warn" data-callout="source-key">
              <TriangleAlert size={15} strokeWidth={2.2} aria-hidden="true" />
              <div><b>{text.confirm.title}</b><br />{text.confirm.warning}</div>
            </div>
            <div className="plugin-facts">
              <div><span>{text.form.name}</span><b>{inspected.name}</b></div>
              <div><span>{text.confirm.fingerprint}</span><b className="market-mono" data-source-fingerprint>{inspected.index.fingerprint}</b></div>
              <div><span>{text.form.indexUrl}</span><b title={inspected.indexUrl}>{inspected.indexUrl}</b></div>
              {inspected.revocation ? <div><span>{text.form.revocationKey}</span><b className="market-mono">{inspected.revocation.fingerprint}</b></div> : null}
            </div>
            <label className="market-source__check">
              <input type="checkbox" checked={checked} disabled={busy} data-source-confirm onChange={(event) => setChecked(event.currentTarget.checked)} />
              <span>{text.confirm.check}</span>
            </label>
          </>
        ) : (
          <>
            <div className="plugin-callout plugin-callout--info">
              <KeyRound size={15} strokeWidth={2.2} aria-hidden="true" />
              <div>{text.form.indexKeyHint}</div>
            </div>
            {field("name", text.form.name)}
            {field("indexUrl", text.form.indexUrl, undefined, true)}
            {field("indexPublicKey", text.form.indexKey, undefined, true)}
            {field("revokedUrl", text.form.revokedUrl, text.form.optional, true)}
            {field("revocationPublicKey", text.form.revocationKey, text.form.optional, true)}
          </>
        )}
        {error ? <p className="plugin-callout plugin-callout--bad" role="alert" data-source-error>{error}</p> : null}
      </div>
      <div className="plugin-dialog__foot">
        <span className="plugin-dialog__grow" />
        <button className="plugin-btn" type="button" disabled={busy} onClick={inspected ? () => { setInspected(null); setChecked(false); setError(null); } : onBack}>{inspected ? text.form.back : text.cancel}</button>
        {inspected ? (
          <button className="plugin-btn plugin-btn--primary" type="button" disabled={busy || !checked} data-action="source-add" onClick={add}>
            {busy ? <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" /> : null}
            {busy ? text.confirm.adding : text.confirm.add}
          </button>
        ) : (
          <button className="plugin-btn plugin-btn--primary" type="button" disabled={busy || !filled} data-action="source-inspect" onClick={inspect}>{text.form.next}</button>
        )}
      </div>
    </>
  );
}
