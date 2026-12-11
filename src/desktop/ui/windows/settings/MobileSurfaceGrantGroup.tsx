import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { ShieldAlert, X } from "lucide-react";
import { mobileGrantsV1, type MobileDeclaredPlugin } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import {
  getMobileSurfaceAudit,
  getMobileSurfaceGrants,
  listenMobileSurfaceGrantsChanged,
  revokeMobileSurfaceGrants,
  setMobileSurfaceGrant,
  type MobileSurfaceAuditEntry,
  type MobileSurfaceGrant,
} from "../../features/plugin-kernel/mobile-surface/api";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { MOBILE_GATEWAY_ID, mobileGrantOwners, ownerTitles, type MobileGrantOwner, type MobileGrantSwitch } from "./mobileGrantRows";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginsSettingsPage.css";
import "./PluginDetailModal.css";

const AUDIT_PREVIEW = 10;
const grantsClient = windowServices.get(mobileGrantsV1);

type Pending = { owner: MobileGrantOwner; item: MobileGrantSwitch };

export function MobileSurfaceGrantGroup({ plugin }: { plugin: PluginStatus }) {
  const copy = useTranslation().settings.pluginHost.mobileGrant;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const [grants, setGrants] = useState<MobileSurfaceGrant[]>([]);
  const [declared, setDeclared] = useState<MobileDeclaredPlugin[]>([]);
  const [audit, setAudit] = useState<MobileSurfaceAuditEntry[]>([]);
  const [showAll, setShowAll] = useState(false);
  const [pending, setPending] = useState<Pending | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const isGateway = plugin.id === MOBILE_GATEWAY_ID;

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    void getMobileSurfaceGrants().then((items) => live && setGrants(items)).catch(() => undefined);
    void getMobileSurfaceAudit().then((items) => live && setAudit(items)).catch(() => undefined);
    void grantsClient.surfaces().then((res) => live && setDeclared(res.plugins)).catch(() => undefined);
    void listenMobileSurfaceGrantsChanged((items) => live && setGrants(items))
      .then((unlisten) => (live ? (stop = unlisten) : unlisten()))
      .catch(() => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, [plugin.id]);

  const owners = mobileGrantOwners(plugin.id, declared, grants, copy, locale);
  if (!isGateway && owners.length === 0) return null;
  const titles = ownerTitles(owners);
  const mine = isGateway ? audit : audit.filter((entry) => entry.pluginId === plugin.id);
  const shown = showAll ? mine : mine.slice(0, AUDIT_PREVIEW);

  const run = (job: Promise<unknown>) => {
    setBusy(true);
    setError(null);
    void job
      .then(() => setPending(null))
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };
  const apply = (owner: MobileGrantOwner, item: MobileGrantSwitch, granted: boolean) =>
    run(setMobileSurfaceGrant(owner.pluginId, granted ? item.level : item.revokeLevel, granted).then((next) => setGrants((list) => [...list.filter((grant) => grant.pluginId !== next.pluginId), next])));

  return (
    <section className="plugin-panel__rules-group" data-mobile-surface-grants={plugin.id}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">{copy.heading}</h4>
      </div>
      <p className="plugin-callout">{`${copy.intro}${copy.phoneOnlyOff}`}</p>
      {error ? <p className="plugin-panel__error-banner">{error}</p> : null}
      {owners.length === 0 ? <p className="plugin-callout">{copy.empty}</p> : null}

      {owners.map((owner) => (
        <div className="plugin-panel__schema-list" key={owner.pluginId} data-mobile-owner={owner.pluginId}>
          <div className="plugin-panel__subhead">
            <span className="plugin-panel__schema-label">
              {owner.title}
              {owner.builtin ? <span className="plugin-panel__pill">{copy.builtinTag}</span> : null}
            </span>
            {owner.anyGranted ? (
              <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action="revoke-all-mobile" disabled={busy} onClick={() => run(revokeMobileSurfaceGrants(owner.pluginId))}>
                {copy.revokeAll}
              </button>
            ) : null}
          </div>
          {owner.switches.map((item) => (
            <div className="plugin-panel__schema-row" key={item.key} data-mobile-level-row={`${owner.pluginId}:${item.key}`}>
              <div className="plugin-panel__schema-copy">
                <span className="plugin-panel__schema-label">
                  {item.title}{" "}
                  <span className="plugin-panel__pill" data-mobile-grant-status={item.granted ? "granted" : "none"}>
                    {item.granted ? copy.granted : copy.notGranted}
                  </span>
                </span>
                <span className="plugin-panel__schema-desc">{item.description}</span>
              </div>
              <div className="plugin-detail__buttons">
                {item.granted ? (
                  <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action={`revoke-mobile-${item.key}`} disabled={busy} onClick={() => apply(owner, item, false)}>
                    {copy.revoke}
                  </button>
                ) : (
                  <button
                    className="plugin-btn plugin-btn--sm"
                    type="button"
                    data-action={`grant-mobile-${item.key}`}
                    disabled={busy}
                    onClick={() => (item.confirm ? setPending({ owner, item }) : apply(owner, item, true))}
                  >
                    {copy.grant}
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
      ))}

      <div className="plugin-panel__schema-list" data-mobile-audit-list>
        <p className="plugin-foot">{copy.auditHeading}</p>
        {mine.length === 0 ? <p className="plugin-foot">{copy.auditEmpty}</p> : null}
        {shown.map((entry, index) => (
          <div className="plugin-panel__schema-row" key={`${entry.at}-${entry.method}-${index}`}>
            <div className="plugin-panel__schema-copy">
              <span className="plugin-panel__schema-label">{copy.auditLine(entry.device, titles.get(entry.pluginId) ?? entry.pluginId, entry.method)}</span>
              <span className="plugin-panel__schema-desc">{`${copy.outcomes[entry.outcome]} · ${new Date(entry.at).toLocaleTimeString(locale === "en" ? "en" : "zh-CN")}`}</span>
            </div>
          </div>
        ))}
        {!showAll && mine.length > AUDIT_PREVIEW ? (
          <button className="plugin-link" type="button" data-action="show-all-mobile-audit" onClick={() => setShowAll(true)}>
            {copy.auditShowAll(mine.length)}
          </button>
        ) : null}
      </div>

      {pending
        ? createPortal(
            <div className="plugin-dialog__backdrop" onMouseDown={(event) => event.target === event.currentTarget && !busy && setPending(null)}>
              <div className="plugin-dialog" role="dialog" aria-modal="true" aria-label={copy.modalTitle(pending.owner.title, pending.item.title)} data-mobile-grant-modal={`${pending.owner.pluginId}:${pending.item.key}`}>
                <div className="plugin-dialog__head">
                  <div className="plugin-dialog__heading">
                    <span className="plugin-dialog__title">{copy.modalTitle(pending.owner.title, pending.item.title)}</span>
                    <span className="plugin-dialog__sub">{pending.owner.pluginId}</span>
                  </div>
                  <div className="plugin-dialog__head-actions">
                    <button className="plugin-icon-btn" type="button" aria-label={copy.cancel} disabled={busy} onClick={() => setPending(null)}>
                      <X size={15} strokeWidth={2.2} aria-hidden="true" />
                    </button>
                  </div>
                </div>
                <div className="plugin-dialog__body">
                  <p className="plugin-callout plugin-callout--warn" data-mobile-control-warning>
                    <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
                    <span>{copy.controlWarning}</span>
                  </p>
                  <p className="plugin-callout">{pending.item.description}</p>
                </div>
                <div className="plugin-dialog__foot">
                  <span className="plugin-dialog__grow" />
                  <button className="plugin-btn plugin-btn--sm" type="button" disabled={busy} onClick={() => setPending(null)}>
                    {copy.cancel}
                  </button>
                  <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-action="confirm-mobile-grant" disabled={busy} onClick={() => apply(pending.owner, pending.item, true)}>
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
