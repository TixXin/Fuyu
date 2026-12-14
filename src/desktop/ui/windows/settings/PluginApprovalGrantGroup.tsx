import { useEffect, useId, useState } from "react";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import {
  getPluginApprovalGrants,
  listenPluginApprovalGrantsChanged,
  setPluginApprovalGrant,
  type ApprovalGrantLevel,
  type PluginApprovalGrant,
} from "../../features/agent-status/approvals/api";
import { useErrorText, useTranslation } from "../../i18n";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

export function PluginApprovalGrantGroup({ plugin, title }: { plugin: PluginStatus; title: string }) {
  const copy = useTranslation().settings.pluginHost.approvalGrant;
  const errorText = useErrorText();
  const groupName = useId();
  const [grant, setGrant] = useState<PluginApprovalGrant | null>(null);
  const [open, setOpen] = useState(false);
  const [choice, setChoice] = useState<ApprovalGrantLevel>("deny-only");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [unsaved, setUnsaved] = useState(false);

  const permissions = plugin.permissions ?? [];
  const declaresRead = permissions.includes("approvals:read");
  const declaresDecide = permissions.includes("approvals:decide");

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    const pick = (items: PluginApprovalGrant[]) => items.find((item) => item.pluginId === plugin.id) ?? null;
    void getPluginApprovalGrants()
      .then((items) => {
        if (live && Array.isArray(items)) setGrant(pick(items));
      })
      .catch(() => undefined);
    void listenPluginApprovalGrantsChanged((items) => {
      if (live && Array.isArray(items)) setGrant(pick(items));
    })
      .then((unlisten) => (live ? (stop = unlisten) : unlisten()))
      .catch(() => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, [plugin.id]);

  if (!declaresRead && !declaresDecide && !grant && !unsaved) return null;

  const statusText = grant
    ? grant.level === "allow-session-and-deny"
      ? copy.allowSessionAndDeny
      : grant.level === "allow-and-deny"
        ? copy.allowAndDeny
        : copy.denyOnly
    : copy.none;

  const openModal = () => {
    const knownLevel =
      grant?.level === "allow-session-and-deny" || grant?.level === "allow-and-deny" || grant?.level === "deny-only"
        ? grant.level
        : "deny-only";
    setChoice(knownLevel);
    setError(null);
    setOpen(true);
  };

  const applyGrant = (level: ApprovalGrantLevel | null) => {
    setBusy(true);
    setError(null);
    void setPluginApprovalGrant(plugin.id, level)
      .then((updated) => {
        setGrant(updated ?? null);
        setUnsaved(false);
        setOpen(false);
      })
      .catch((failure: unknown) => {
        setError(level === null ? copy.revokeUnsaved : errorText(failure));
        if (level === null) setUnsaved(true);
      })
      .finally(() => setBusy(false));
  };

  return (
    <section className="plugin-panel__rules-group" data-plugin-approval-grant={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">{copy.heading}</h4>
        {declaresDecide || grant ? <span className="plugin-panel__pill" data-approval-grant-status={grant?.level ?? "none"}>{statusText}</span> : null}
      </div>

      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}

      {declaresRead && !declaresDecide && !grant ? <p className="plugin-callout">{copy.readOnly}</p> : null}

      {declaresDecide || grant || unsaved ? (
        <div className="plugin-panel__schema-list">
          <div className="plugin-panel__schema-row">
            <div className="plugin-panel__schema-copy">
              <span className="plugin-panel__schema-label">{copy.statusLabel}</span>
              <span className="plugin-panel__schema-desc">{copy.riskWarning}</span>
            </div>
            <div className="plugin-detail__buttons">
              {declaresDecide ? (
                <button
                  className="plugin-btn plugin-btn--sm"
                  type="button"
                  data-action="open-approval-grant"
                  disabled={busy}
                  onClick={openModal}
                >
                  {grant ? copy.change : copy.grant}
                </button>
              ) : null}
              {grant || unsaved ? (
                <button
                  className="plugin-btn plugin-btn--sm plugin-btn--danger"
                  type="button"
                  data-action="revoke-approval-grant"
                  disabled={busy}
                  onClick={() => applyGrant(null)}
                >
                  {copy.revoke}
                </button>
              ) : null}
            </div>
          </div>
        </div>
      ) : null}

      {open
        ? createPortal(
            <div className="plugin-dialog__backdrop" onMouseDown={(event) => event.target === event.currentTarget && !busy && setOpen(false)}>
              <div className="plugin-dialog" role="dialog" aria-modal="true" aria-label={copy.modalTitle(title)} data-approval-grant-modal={plugin.id}>
                <div className="plugin-dialog__head">
                  <div className="plugin-dialog__heading">
                    <span className="plugin-dialog__title">{copy.modalTitle(title)}</span>
                    <span className="plugin-dialog__sub">{plugin.id}</span>
                  </div>
                  <div className="plugin-dialog__head-actions">
                    <button className="plugin-icon-btn" type="button" aria-label={copy.cancel} disabled={busy} onClick={() => setOpen(false)}>
                      <X size={15} strokeWidth={2.2} aria-hidden="true" />
                    </button>
                  </div>
                </div>
                <div className="plugin-dialog__body">
                  <p className="plugin-callout plugin-callout--warn" data-approval-risk-warning>
                    <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
                    <span>{copy.riskWarning}</span>
                  </p>
                  <div className="plugin-card" role="radiogroup" aria-label={copy.statusLabel}>
                    <label className="plugin-check" data-grant-option="deny-only">
                      <input
                        type="radio"
                        name={groupName}
                        value="deny-only"
                        checked={choice === "deny-only"}
                        disabled={busy}
                        onChange={() => setChoice("deny-only")}
                      />
                      <span>
                        <b>{copy.denyOnlyTitle}</b>
                        <br />
                        <span>{copy.denyOnlyDesc}</span>
                      </span>
                    </label>
                    <label className="plugin-check" data-grant-option="allow-and-deny">
                      <input
                        type="radio"
                        name={groupName}
                        value="allow-and-deny"
                        checked={choice === "allow-and-deny"}
                        disabled={busy}
                        onChange={() => setChoice("allow-and-deny")}
                      />
                      <span>
                        <b>{copy.allowAndDenyTitle}</b>
                        <br />
                        <span>{copy.allowAndDenyDesc}</span>
                      </span>
                    </label>
                    <label className="plugin-check" data-grant-option="allow-session-and-deny">
                      <input
                        type="radio"
                        name={groupName}
                        value="allow-session-and-deny"
                        checked={choice === "allow-session-and-deny"}
                        disabled={busy}
                        onChange={() => setChoice("allow-session-and-deny")}
                      />
                      <span>
                        <b>{copy.allowSessionAndDenyTitle}</b>
                        <br />
                        <span>{copy.allowSessionAndDenyDesc}</span>
                      </span>
                    </label>
                  </div>
                </div>
                <div className="plugin-dialog__foot">
                  <span className="plugin-dialog__grow" />
                  <button className="plugin-btn plugin-btn--sm" type="button" disabled={busy} onClick={() => setOpen(false)}>
                    {copy.cancel}
                  </button>
                  <button
                    className="plugin-btn plugin-btn--sm plugin-btn--primary"
                    type="button"
                    data-action="confirm-approval-grant"
                    disabled={busy}
                    onClick={() => applyGrant(choice)}
                  >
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
