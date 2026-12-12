import { useState } from "react";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import { setPluginPointerGrant, setPluginSystemGrant } from "../../features/plugin-kernel/api";
import { setPluginSelectionGrant } from "../../features/plugin-kernel/selection/api";
import { useErrorText, useTranslation } from "../../i18n";
import { grantableHere, needKey, type GrantNeed } from "./pluginGrantNeeds";
import { restartPlugin } from "./pluginMarketActions";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

export interface PluginGrantPromptProps {
  pluginId: string;
  title: string;
  needs: readonly GrantNeed[];
  restart: boolean;
  onClose: () => void;
  onOpenDetails?: () => void;
}

function grant(pluginId: string, need: GrantNeed): Promise<unknown> {
  switch (need.kind) {
    case "system":
      return setPluginSystemGrant(pluginId, need.scope, true);
    case "pointer":
      return setPluginPointerGrant(pluginId, need.scope, true);
    case "selection":
      return setPluginSelectionGrant(pluginId, true);
    case "approvals":
      return Promise.resolve();
  }
}

export function PluginGrantPrompt({ pluginId, title, needs, restart, onClose, onOpenDetails }: PluginGrantPromptProps) {
  const t = useTranslation().settings.pluginHost;
  const copy = t.grantPrompt;
  const errorText = useErrorText();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const grantable = needs.filter(grantableHere);

  const describe = (need: GrantNeed): { title: string; description: string } => {
    switch (need.kind) {
      case "system":
        return t.systemGrant.scopes[need.scope];
      case "pointer":
        return t.pointerGrant.scopes[need.scope];
      case "selection":
        return { title: t.selectionGrant.title, description: t.selectionGrant.description };
      case "approvals":
        return { title: copy.approvalsTitle, description: copy.approvalsDescription };
    }
  };

  const warnings = [
    needs.some((need) => need.kind === "system") ? t.systemGrant.riskWarning : null,
    needs.some((need) => need.kind === "pointer") ? t.pointerGrant.riskWarning : null,
    needs.some((need) => need.kind === "selection") ? t.selectionGrant.riskWarning : null,
  ].filter((text): text is string => text !== null);

  const allow = async () => {
    setBusy(true);
    setError(null);
    try {
      for (const need of grantable) await grant(pluginId, need);
      if (restart) await restartPlugin(pluginId);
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
          <p className="plugin-callout">{copy.intro}</p>
          <div className="plugin-panel__schema-list">
            {needs.map((need) => {
              const item = describe(need);
              return (
                <div className="plugin-panel__schema-row" key={needKey(need)} data-grant-need={needKey(need)}>
                  <div className="plugin-panel__schema-copy">
                    <span className="plugin-panel__schema-label">
                      {item.title}
                      {grantableHere(need) ? null : <> <span className="plugin-panel__pill">{copy.inDetails}</span></>}
                    </span>
                    <span className="plugin-panel__schema-desc">{item.description}</span>
                  </div>
                </div>
              );
            })}
          </div>
          {warnings.map((text) => (
            <p key={text} className="plugin-callout plugin-callout--warn">
              <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
              <span>{text}</span>
            </p>
          ))}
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
            <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-action="grant-allow" disabled={busy} onClick={() => void allow()}>
              {copy.allow}
            </button>
          ) : null}
        </div>
      </div>
    </div>,
    document.body,
  );
}
