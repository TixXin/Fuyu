import { useState } from "react";
import type { MarketRevocation } from "@fuyu/plugin-services";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { allowPluginNeeds } from "./pluginGrantActions";
import { PluginGrantMarketWarning, PluginGrantNeedList, PluginGrantWarnings } from "./PluginGrantNeedList";
import { grantableHere, hasChoosableNeed, needKey, type GrantNeed } from "./pluginGrantNeeds";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

export interface PluginGrantPromptProps {
  pluginId: string;
  title: string;
  needs: readonly GrantNeed[];
  restart: boolean;
  warning?: MarketRevocation["reasons"] | null;
  onClose: () => void;
  onOpenDetails?: () => void;
}

export function PluginGrantPrompt({ pluginId, title, needs, restart, warning, onClose, onOpenDetails }: PluginGrantPromptProps) {
  const copy = useTranslation().settings.pluginHost.grantPrompt;
  const errorText = useErrorText();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const grantable = needs.filter(grantableHere);
  const phone = hasChoosableNeed(needs);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set(grantable.map(needKey)));
  const selected = phone ? grantable.filter((need) => chosen.has(needKey(need))) : needs;
  const toggle = (key: string) =>
    setChosen((current) => {
      const next = new Set(current);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  const allow = async () => {
    setBusy(true);
    setError(null);
    try {
      await allowPluginNeeds(pluginId, selected, restart);
      onClose();
    } catch (failure) {
      setError(errorText(failure));
    } finally {
      setBusy(false);
    }
  };

  return createPortal(
    <div className="plugin-dialog__backdrop" onMouseDown={(event) => event.target === event.currentTarget && !busy && onClose()}>
      <div className="plugin-dialog" role="dialog" aria-modal="true" aria-label={copy.title(title)} data-grant-prompt={pluginId}>
        <div className="plugin-dialog__head">
          <div className="plugin-dialog__heading">
            <span className="plugin-dialog__title">{copy.title(title)}</span>
            <span className="plugin-dialog__sub">{pluginId}</span>
          </div>
          <div className="plugin-dialog__head-actions">
            <button className="plugin-icon-btn" type="button" aria-label={copy.later} disabled={busy} onClick={onClose}>
              <X size={15} strokeWidth={2.2} aria-hidden="true" />
            </button>
          </div>
        </div>
        <div className="plugin-dialog__body">
          {warning ? <PluginGrantMarketWarning reasons={warning} /> : null}
          <p className="plugin-callout">{phone ? copy.phone.intro : copy.intro}</p>
          <PluginGrantNeedList needs={needs} choice={phone ? { chosen, disabled: busy, onToggle: toggle } : undefined} />
          {phone && selected.some((need) => need.kind === "approvals" || (need.kind === "system" && need.scope === "computer")) ? (
            <p className="plugin-callout plugin-callout--warn" data-phone-warning>
              <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
              <span>{copy.phone.warning}</span>
            </p>
          ) : null}
          <PluginGrantWarnings needs={phone ? selected : needs} />
          {busy && restart ? <p className="plugin-callout">{copy.restarting}</p> : null}
          {error ? <p className="plugin-panel__error-banner" role="alert">{error}</p> : null}
        </div>
        <div className="plugin-dialog__foot">
          {onOpenDetails ? (
            <button className="plugin-btn plugin-btn--sm" type="button" data-action="grant-open-details" disabled={busy} onClick={onOpenDetails}>
              {copy.openDetails}
            </button>
          ) : null}
          <span className="plugin-dialog__grow" />
          <button className="plugin-btn plugin-btn--sm" type="button" data-action="grant-later" disabled={busy} onClick={onClose}>
            {copy.later}
          </button>
          {grantable.length > 0 ? (
            <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-action="grant-allow" disabled={busy || selected.length === 0} title={phone && selected.length === 0 ? copy.phone.chooseOne : undefined} onClick={() => void allow()}>
              {phone ? copy.phone.allow(selected.length) : grantable.length > 1 ? copy.allowAll : copy.allow}
            </button>
          ) : null}
        </div>
      </div>
    </div>,
    document.body,
  );
}
