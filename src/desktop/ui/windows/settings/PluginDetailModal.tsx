import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { Info, Store, Trash2, X } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { isManualSignatureVerified, PluginEnableSwitch, PluginRowNotes, PluginSetupNote, useVersionText, type RowAction } from "./InstalledPluginRow";
import { OfficialMark } from "./OfficialMark";
import { PluginLogo } from "./PluginLogo";
import { PluginNoticeSwitch } from "./PluginNoticeSwitch";
import { PluginSurfacePrefs } from "./PluginSurfacePrefs";
import type { AccessReader } from "./PluginAccessRecord";
import { PluginActivityTab, PluginCommandsTab, PluginOverviewExtras, PluginSettingsTab } from "./PluginDetailTabs";
import { PluginDependentsList } from "./PluginDependentsList";
import { PluginDiagnosisTab, type DiagnosisLinks } from "./PluginDiagnosisTab";
import { findPluginDependents, hasPluginDependents } from "./pluginDependents";
import { pluginTrustOf, type InstalledEntry } from "./pluginEntries";
import { marketClient } from "./pluginMarketActions";
import type { PluginDetailTab } from "./pluginPageHandoff";
import { PluginWhereLine } from "./PluginPlaceTags";
import { PluginTrustNote } from "./PluginTrustNote";
import { versionStanding } from "./pluginReach";
import { detailText } from "./pluginServiceStatus";
import "./PluginDetailModal.css";
import "./InstalledPlugins.css";

const FOCUSABLE = "button:not(:disabled), input:not(:disabled), select:not(:disabled), a[href], summary, [tabindex]:not([tabindex='-1'])";
const TABS: readonly PluginDetailTab[] = ["overview", "settings", "commands", "activity", "diagnosis"];
const NO_LINKS: DiagnosisLinks = { plugins: [], market: null };

export function PluginDetailModal({ entry, initialTab = "overview", startUninstall = false, stale, readAccess, diagnosis = NO_LINKS, onClose, onAction, onRequestDisable, onOpenShortcuts }: {
  entry: InstalledEntry;
  initialTab?: PluginDetailTab;
  startUninstall?: boolean;
  stale: boolean;
  readAccess?: AccessReader;
  diagnosis?: DiagnosisLinks;
  onClose: () => void;
  onAction: (action: RowAction) => void;
  onRequestDisable?: (entry: InstalledEntry) => boolean;
  onOpenShortcuts?: () => void;
}) {
  const t = useTranslation().settings.pluginHost;
  const text = t.page;
  const errorText = useErrorText();
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const tabs = entry.settings === false ? TABS.filter((key) => key !== "settings") : TABS;
  const [tab, setTab] = useState<PluginDetailTab>(tabs.includes(initialTab) ? initialTab : "overview");
  const [confirming, setConfirming] = useState(startUninstall);
  const [removeData, setRemoveData] = useState(false);
  const uninstallDependents = findPluginDependents(entry.id, diagnosis.plugins, "uninstall");
  const stoppableRequired = uninstallDependents.required.filter((item) => item.enabled && item.managed);
  const [disableRequired, setDisableRequired] = useState(stoppableRequired.length > 0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    dialogRef.current?.querySelector<HTMLElement>(`[data-tab='${tab}']`)?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [tab]);

  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeRef.current?.focus();
    return () => before?.focus();
  }, []);

  const { status } = entry;
  const dev = !entry.managed;
  const technical = detailText(entry.plugin, t);
  const version = useVersionText(entry);
  const manual = entry.source === "manual";
  const trust = pluginTrustOf(entry);
  const manualVerified = manual && isManualSignatureVerified(entry);
  const manualSignatureText = !manual
    ? null
    : entry.signature?.status === "verified-market"
      ? text.detail.signature.verifiedMarket(entry.signature.keyId ?? null)
      : entry.signature?.status === "verified-author"
        ? text.detail.signature.verifiedAuthor(entry.signature.keyId ?? null)
        : entry.signature?.status === "unverified" && entry.signature.reason === "mismatch"
          ? text.detail.signature.unverifiedMismatch
          : text.detail.signature.unverifiedMissing;
  const fromDisk = manual || entry.source === "local";
  const newer = manual && versionStanding(entry.version, entry.marketVersion) === "newer";
  const facts: [string, string][] = [
    ...(manual && entry.version ? [[text.detail.facts.version, text.versions.local(entry.version)] as [string, string]] : []),
    ...(manual && entry.marketVersion ? [[text.detail.facts.marketVersion, `v${entry.marketVersion}`] as [string, string]] : []),
    [text.detail.facts.source, text.sources[entry.source]],
    ...(manualSignatureText ? [[text.detail.facts.signature, manualSignatureText] as [string, string]] : []),
    ...(entry.publisher && fromDisk ? [[text.detail.facts.publisher, entry.publisher] as [string, string]] : []),
    [text.detail.facts.id, entry.id],
  ];

  const uninstall = () => {
    setBusy(true);
    setError(null);
    void (async () => {
      await marketClient.uninstall({ id: entry.id, removeData });
      if (disableRequired) {
        for (const dep of stoppableRequired) {
          await marketClient.setEnabled({ id: dep.id, enabled: false });
        }
      }
      onClose();
    })()
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") return (event.preventDefault(), event.stopPropagation(), onClose());
    if (event.key !== "Tab") return;
    const items = [...(dialogRef.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])].filter((el) => el.offsetParent !== null);
    if (items.length === 0) return;
    const [first, last] = [items[0], items[items.length - 1]];
    if (event.shiftKey && document.activeElement === first) (event.preventDefault(), last.focus());
    else if (!event.shiftKey && document.activeElement === last) (event.preventDefault(), first.focus());
  };

  const onTabKey = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const index = tabs.indexOf(tab);
    const next = tabs[(index + (event.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length];
    setTab(next);
    const list = event.currentTarget;
    requestAnimationFrame(() => list.querySelector<HTMLButtonElement>(`[data-tab='${next}']`)?.focus());
  };

  return createPortal(
    <div className="plugin-dialog__backdrop" onMouseDown={(event) => event.target === event.currentTarget && !busy && onClose()}>
      <div ref={dialogRef} className="plugin-dialog" role="dialog" aria-modal="true" aria-label={entry.title} data-plugin-detail={entry.id} onKeyDown={onKeyDown}>
        <div className="plugin-dialog__head">
          <PluginLogo sources={entry.icons} title={entry.title} size="lg" dim={status.dot !== "ok"}>
            <span className={`plugin-icon__dot plugin-icon__dot--${status.dot}`} />
          </PluginLogo>
          <div className="plugin-dialog__heading">
            <div className="plugin-row__line plugin-row__line--wrap">
              <span className="plugin-dialog__title">{entry.title}</span>
              {entry.source === "official" ? <OfficialMark /> : null}
              {manual ? (
                manualVerified
                  ? <span className="plugin-badge plugin-badge--new" data-badge="signed">{text.badges.signed}</span>
                  : <span className="plugin-badge plugin-badge--warn" data-badge="unverified">{text.badges.unverified}</span>
              ) : null}
              {entry.plugin.tier === "restricted" ? <span className="plugin-badge" data-badge="restricted">{text.badges.restricted}</span> : null}
            </div>
            <span className="plugin-dialog__sub">
              {[fromDisk ? null : entry.publisher, version?.text, fromDisk ? text.sources[entry.source] : null, status.label ? text.labels[status.label] : text.running].filter(Boolean).join(" · ")}
            </span>
          </div>
          <div className="plugin-dialog__head-actions">
            <PluginEnableSwitch entry={entry} stale={stale} onRequestDisable={onRequestDisable} />
            <button ref={closeRef} className="plugin-icon-btn" type="button" aria-label={text.detail.close} title={text.detail.close} disabled={busy} onClick={onClose}>
              <X size={15} strokeWidth={2.2} aria-hidden="true" />
            </button>
          </div>
        </div>
        <div className="plugin-tabs" role="tablist" onKeyDown={onTabKey}>
          {tabs.map((key) => (
            <button key={key} className="plugin-tabs__tab" type="button" role="tab" data-tab={key} aria-selected={tab === key} tabIndex={tab === key ? 0 : -1} onClick={() => setTab(key)}>
              {text.detail.tabs[key]}
            </button>
          ))}
        </div>
        <div className="plugin-dialog__body" role="tabpanel" data-panel={tab}>
          {tab === "overview" ? (
            <>
              {entry.setup ? <PluginSetupNote setup={entry.setup} onOpenSettings={() => setTab("settings")} full /> : null}
              <PluginRowNotes status={status} onAction={onAction} full skip={trust === "restricted" ? "interfaceHeld" : undefined} />
              {entry.description ? <p className="plugin-dialog__desc">{entry.description}</p> : null}
              <PluginWhereLine entry={entry} stale={stale} onOpenSettings={() => setTab("settings")} />
              {trust ? <PluginTrustNote entry={entry} trust={trust} stale={stale} /> : null}
              <PluginNoticeSwitch entry={entry} />
              <PluginSurfacePrefs entry={entry} />
              <PluginOverviewExtras entry={entry} />
              <div className="plugin-facts">
                {facts.map(([label, value]) => (
                  <div key={label}><span>{label}</span><b title={value}>{value}</b></div>
                ))}
              </div>
              {newer && entry.version && entry.marketVersion ? (
                <p className="plugin-callout plugin-callout--info" data-newer-than-market>
                  <Info size={15} strokeWidth={2.2} aria-hidden="true" />
                  <span>{text.detail.newerThanMarket(entry.version, entry.marketVersion)}</span>
                </p>
              ) : null}
              {technical ? (
                <p className="plugin-callout"><b>{text.detail.technical}</b> {technical}</p>
              ) : null}
            </>
          ) : tab === "settings" ? (
            <PluginSettingsTab entry={entry} />
          ) : tab === "commands" ? (
            <PluginCommandsTab entry={entry} stale={stale} onOpenShortcuts={onOpenShortcuts} />
          ) : tab === "diagnosis" ? (
            <PluginDiagnosisTab entry={entry} stale={stale} links={diagnosis} />
          ) : (
            <PluginActivityTab entry={entry} readAccess={stale ? undefined : readAccess} restartDisabled={stale || !entry.managed || !entry.enabled} onRestart={() => onAction("restart")} />
          )}
        </div>
        <div className="plugin-dialog__foot">
          {confirming ? (
            <div className="plugin-callout plugin-callout--bad plugin-dialog__confirm" data-uninstall-confirm>
              <Trash2 size={15} strokeWidth={2.2} aria-hidden="true" />
              <div>
                <b>{dev ? text.detail.removePrompt(entry.title) : text.detail.uninstallPrompt(entry.title)}</b> {dev ? (entry.plugin.source === "dev" ? text.detail.removeNote : text.detail.removeNoteFile) : text.detail.uninstallNote}
                {hasPluginDependents(uninstallDependents) ? <PluginDependentsList dependents={uninstallDependents} mode="uninstall" /> : null}
                {stoppableRequired.length > 0 ? (
                  <label className="plugin-check" data-uninstall-disable-required>
                    <input type="checkbox" checked={disableRequired} disabled={busy} onChange={(event) => setDisableRequired(event.currentTarget.checked)} />
                    <span>{text.detail.dependents.alsoDisableRequired(stoppableRequired.length)}</span>
                  </label>
                ) : null}
                <label className="plugin-check">
                  <input type="checkbox" checked={removeData} disabled={busy} onChange={(event) => setRemoveData(event.currentTarget.checked)} />
                  <span>{text.detail.removeData}</span>
                </label>
                {error ? <p className="plugin-dialog__error">{error}</p> : null}
                <div className="plugin-detail__buttons">
                  <button className="plugin-btn plugin-btn--sm" type="button" disabled={busy} onClick={() => setConfirming(false)}>{text.detail.cancel}</button>
                  <button className="plugin-btn plugin-btn--sm plugin-btn--danger-solid" type="button" disabled={busy} data-action="confirm-uninstall-plugin" onClick={uninstall}>
                    {busy ? (dev ? text.detail.removing : text.detail.uninstalling) : (dev ? text.detail.confirmRemove : text.detail.confirmUninstall)}
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <>
              {entry.market ? (
                <button className="plugin-btn plugin-btn--sm plugin-btn--ghost" type="button" data-action="view-in-market" onClick={() => onAction("whatsNew")}>
                  <Store size={13} strokeWidth={2.2} aria-hidden="true" />
                  {text.detail.viewInMarket}
                </button>
              ) : null}
              <span className="plugin-dialog__grow" />
              {entry.removable ? (
                <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" data-action="uninstall-plugin" disabled={stale} onClick={() => setConfirming(true)}>
                  <Trash2 size={13} strokeWidth={2.2} aria-hidden="true" />
                  {dev ? text.detail.remove : text.detail.uninstall}
                </button>
              ) : null}
            </>
          )}
        </div>
      </div>
    </div>,
    document.querySelector(".settings-stage") ?? document.getElementById("page") ?? document.body,
  );
}
