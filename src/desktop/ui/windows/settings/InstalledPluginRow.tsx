import { useId, useState, type MouseEvent, type ReactNode } from "react";
import { Activity, AlertCircle, Download, Info, KeyRound, RotateCcw, ScrollText, Settings, ShieldAlert, SlidersHorizontal, Store, Trash2 } from "lucide-react";
import type { MarketLocalizedText } from "@fuyu/plugin-services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import type { SettingsPluginPageText } from "../../i18n/sections/settings/pluginPage";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import type { InstalledEntry } from "./pluginEntries";
import { marketClient } from "./pluginMarketActions";
import { capabilityItems, localized } from "./pluginMarketModel";
import { plainCapabilityDetail } from "./pluginCapabilityNames";
import { OfficialMark } from "./OfficialMark";
import { PluginLogo } from "./PluginLogo";
import { PluginMenu, type PluginMenuItem } from "./PluginMenu";
import { PluginPlaceTags } from "./PluginPlaceTags";
import { versionStanding } from "./pluginReach";
import { rowNotes, type RowNote } from "./pluginRowStatus";
import type { PluginSetupNeed } from "./pluginSetupStore";
import "./PluginDevLog.css";

export type RowAction = "grant" | "turnOnRequired" | "getRequired" | "restart" | "log" | "turnOnProvider" | "diagnostics" | "uninstall" | "review" | "update" | "whatsNew" | "devLog" | "devReload" | "trust";

const INTERACTIVE = "button, input, label, a, .settings-switch";

const NOTE_TONES: Record<RowNote["kind"], "bad" | "warn" | "info"> = {
  failed: "bad", grant: "warn", paused: "bad", waiting: "info", requires: "warn", unreachable: "bad", interfaceHeld: "warn", revoked: "bad", warned: "warn", trust: "warn", held: "info", update: "info",
};

export function reasonTexts(reasons: readonly (MarketLocalizedText | string)[], locale: string): string[] {
  return reasons.map((reason) => localized(reason, locale, "")).filter(Boolean);
}

function revokedReasons(failure: unknown): (MarketLocalizedText | string)[] | null {
  if (!failure || typeof failure !== "object" || (failure as { code?: unknown }).code !== "revoked") return null;
  const reasons = (failure as { data?: { reasons?: unknown } }).data?.reasons;
  return Array.isArray(reasons) ? reasons : [];
}

export function useNoteParts(note: RowNote): { text: string; icon: ReactNode; details?: string[]; actions: [RowAction, string, boolean][] } {
  const t = useTranslation().settings.pluginHost;
  const { locale } = useLocale();
  const page = t.page;
  const providerName = note.kind === "waiting" && note.provider ? t.builtinNames[note.provider] : null;
  switch (note.kind) {
    case "failed":
      return { text: page.notes.failed, details: note.text ? [note.text] : [], icon: <AlertCircle size={13} strokeWidth={2.2} />, actions: [["restart", page.actions.restart, false], ["log", page.actions.viewLog, false]] };
    case "grant":
      return { text: page.notes.grant(note.count), icon: <ShieldAlert size={13} strokeWidth={2.2} />, actions: [["grant", page.actions.grant(note.count), true]] };
    case "paused":
      return { text: page.notes.paused(note.errors, note.seconds), icon: <AlertCircle size={13} strokeWidth={2.2} />, actions: [["restart", page.actions.turnBackOn, false], ["log", page.actions.viewLog, false]] };
    case "waiting":
      if (!providerName) return { text: page.notes.waitingNobody, icon: <Info size={13} strokeWidth={2.2} />, actions: [["diagnostics", page.actions.diagnostics, false]] };
      if (note.providerState === "off") return { text: page.notes.waitingOff(providerName), icon: <Info size={13} strokeWidth={2.2} />, actions: [["turnOnProvider", page.actions.turnOn(providerName), false]] };
      if (note.providerState === "unreachable") return { text: page.notes.waitingUnreachable(providerName), icon: <AlertCircle size={13} strokeWidth={2.2} />, actions: [["diagnostics", page.actions.diagnostics, false]] };
      return {
        text: note.providerState === "down" ? page.notes.waitingDown(providerName) : page.notes.waitingStarting(providerName),
        icon: note.providerState === "down" ? <AlertCircle size={13} strokeWidth={2.2} /> : <Info size={13} strokeWidth={2.2} />,
        actions: [["diagnostics", page.actions.diagnostics, false]],
      };
    case "requires": {
      const [first] = note.missing;
      const firstName = first ? first.title ?? first.id : "";
      const step: [RowAction, string, boolean] = first?.off
        ? ["turnOnRequired", page.actions.turnOn(firstName), true]
        : first?.listed
          ? ["getRequired", first.found ? page.actions.updateRequired(firstName) : page.actions.getRequired(firstName), true]
          : ["diagnostics", page.actions.diagnostics, false];
      return {
        text: page.notes.requires(note.missing.map((item) => page.notes.requiresItem(item.title ?? item.id, item.found, item.off)).join(locale === "en" ? ", " : "、")),
        icon: <Info size={13} strokeWidth={2.2} />,
        actions: [step],
      };
    }
    case "unreachable":
      return { text: page.notes.unreachable(note.windows.join(", ")), icon: <AlertCircle size={13} strokeWidth={2.2} />, actions: [] };
    case "interfaceHeld":
      return { text: page.notes.interfaceHeld, icon: <ShieldAlert size={13} strokeWidth={2.2} />, actions: [["trust", page.actions.trust, false]] };
    case "revoked":
      return {
        text: note.fixVersion ? page.notes.revokedFix(note.fixVersion) : page.notes.revoked,
        icon: <ShieldAlert size={13} strokeWidth={2.2} />,
        details: reasonTexts(note.reasons, locale),
        actions: note.fixVersion
          ? [["update", page.actions.reviewUpdate, true], ["uninstall", page.actions.uninstall, false]]
          : [["uninstall", page.actions.uninstall, false]],
      };
    case "warned":
      return { text: page.notes.warned, icon: <ShieldAlert size={13} strokeWidth={2.2} />, details: reasonTexts(note.reasons, locale), actions: note.update ? [["update", page.actions.update, false]] : [] };
    case "held": {
      const join = (list: readonly string[]) => list.join(locale === "en" ? ", " : "、");
      const details = capabilityItems(note.added).map((item) => {
        const detail = plainCapabilityDetail(item, t);
        const title = t.marketPage.capabilities.titles[item.kind];
        return detail.length > 0 ? page.notes.heldItem(title, join(detail)) : title;
      });
      return { text: page.notes.held(note.version), icon: <Download size={13} strokeWidth={2.2} />, details, actions: [["update", page.actions.reviewUpdate, true], ["whatsNew", page.actions.whatsNew, false]] };
    }
    case "trust":
      return { text: page.notes.trust(note.version), icon: <KeyRound size={13} strokeWidth={2.2} />, actions: [["review", page.actions.review, false]] };
    case "update":
      return note.fresh
        ? { text: page.notes.updateFresh(note.version), icon: <Download size={13} strokeWidth={2.2} />, actions: [["update", page.actions.updateNow, false]] }
        : { text: page.notes.update(note.version), icon: <Download size={13} strokeWidth={2.2} />, actions: [["update", page.actions.update, true], ["whatsNew", page.actions.whatsNew, false]] };
  }
}

export function PluginRowNote({ note, onAction, full = false }: { note: RowNote; onAction: (action: RowAction) => void; full?: boolean }) {
  const parts = useNoteParts(note);
  return (
    <div className={`plugin-note plugin-note--${NOTE_TONES[note.kind]}${full ? " plugin-note--full" : ""}`} data-note={note.kind}>
      <span className="plugin-note__text">
        <span className="plugin-note__icon" aria-hidden="true">{parts.icon}</span>
        <span>{parts.text}</span>
      </span>
      {parts.actions.length > 0 ? (
        <span className="plugin-note__actions">
          {parts.actions.map(([action, label, primary]) => (
            <button key={action} className={`plugin-btn plugin-btn--sm${primary ? " plugin-btn--primary" : ""}`} type="button" data-row-action={action} onClick={() => onAction(action)}>
              {label}
            </button>
          ))}
        </span>
      ) : null}
      {parts.details?.length ? (
        <ul className="plugin-note__list">
          {parts.details.map((line) => <li key={line}>{line}</li>)}
        </ul>
      ) : null}
    </div>
  );
}

export function PluginRowNotes({ status, onAction, full = false, skip }: { status: InstalledEntry["status"]; onAction: (action: RowAction) => void; full?: boolean; skip?: RowNote["kind"] }) {
  return rowNotes(status).filter((note) => note.kind !== skip).map((note) => <PluginRowNote key={note.kind} note={note} onAction={onAction} full={full} />);
}

export function PluginSetupNote({ setup, onOpenSettings, full = false }: { setup: PluginSetupNeed; onOpenSettings: () => void; full?: boolean }) {
  const text = useTranslation().settings.pluginHost.page.setup;
  return (
    <div className={`plugin-note plugin-note--info${full ? " plugin-note--full" : ""}`} data-note="setup">
      <span className="plugin-note__text">
        <span className="plugin-note__icon" aria-hidden="true"><SlidersHorizontal size={13} strokeWidth={2.2} /></span>
        <span>{text.note(setup.hint)}</span>
      </span>
      <span className="plugin-note__actions">
        <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-row-action="setup" onClick={onOpenSettings}>{text.go}</button>
      </span>
    </div>
  );
}

export function PluginEnableSwitch({ entry, stale, onRequestDisable }: {
  entry: InstalledEntry;
  stale: boolean;
  onRequestDisable?: (entry: InstalledEntry) => boolean;
}) {
  const text = useTranslation().settings.pluginHost.page;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const id = useId();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!entry.managed) return null;
  const locked = entry.revocation?.level === "disable" && !entry.enabled;
  const explain = (failure: unknown) => {
    const reasons = revokedReasons(failure);
    if (!reasons) return errorText(failure);
    const texts = reasonTexts(reasons, locale);
    return texts.length > 0 ? text.notes.revokedError(texts.join(locale === "en" ? "; " : "；")) : text.notes.revokedSwitch;
  };
  const toggle = (enabled: boolean) => {
    if (!enabled && onRequestDisable?.(entry)) return;
    setBusy(true);
    setError(null);
    void marketClient
      .setEnabled({ id: entry.id, enabled })
      .catch((failure: unknown) => setError(explain(failure)))
      .finally(() => setBusy(false));
  };
  return (
    <span className="plugin-row__switch" title={error ?? (locked ? text.notes.revokedSwitch : undefined)} data-error={error ? "true" : undefined} data-locked={locked ? "true" : undefined}>
      <SettingsSwitch id={id} checked={entry.enabled} disabled={busy || stale || locked} ariaLabel={text.actions.enabled(entry.title)} onChange={toggle} />
    </span>
  );
}

function rowMenu(entry: InstalledEntry, stale: boolean, text: SettingsPluginPageText, onAction: (action: RowAction) => void): PluginMenuItem[] {
  const items: PluginMenuItem[] = [
    { key: "restart", label: text.actions.restart, icon: <RotateCcw size={14} strokeWidth={2} />, disabled: stale || !entry.managed || !entry.enabled, onSelect: () => onAction("restart") },
    { key: "log", label: text.actions.viewLog, icon: <Activity size={14} strokeWidth={2} />, onSelect: () => onAction("log") },
  ];
  if (entry.market) items.push({ key: "market", label: text.detail.viewInMarket, icon: <Store size={14} strokeWidth={2} />, onSelect: () => onAction("whatsNew") });
  if (entry.removable) items.push({ key: "uninstall", label: entry.managed ? text.actions.uninstall : text.actions.remove, icon: <Trash2 size={14} strokeWidth={2} />, danger: true, separatorBefore: true, disabled: stale, onSelect: () => onAction("uninstall") });
  return items;
}

function PluginDevTools({ entry, stale, onAction }: { entry: InstalledEntry; stale: boolean; onAction: (action: RowAction) => void }) {
  const text = useTranslation().settings.pluginHost.page.devTools;
  return (
    <div className="plugin-row__dev" data-dev-tools={entry.id}>
      <button className="plugin-btn plugin-btn--sm" type="button" data-row-action="devLog" disabled={stale} onClick={() => onAction("devLog")}>
        <ScrollText size={12} strokeWidth={2.2} aria-hidden="true" />
        {text.log}
      </button>
      <button className="plugin-btn plugin-btn--sm" type="button" data-row-action="devReload" title={text.reloadTitle} disabled={stale || !entry.enabled} onClick={() => onAction("devReload")}>
        <RotateCcw size={12} strokeWidth={2.2} aria-hidden="true" />
        {text.reload}
      </button>
    </div>
  );
}

export function useVersionText(entry: InstalledEntry): { text: string; strong: boolean } | null {
  const versions = useTranslation().settings.pluginHost.page.versions;
  if (!entry.version) return null;
  if (entry.source === "manual" && versionStanding(entry.version, entry.marketVersion) === "newer") return { text: versions.localNewer(entry.version), strong: true };
  return { text: `v${entry.version}`, strong: false };
}

export function isManualSignatureVerified(entry: InstalledEntry): boolean {
  return entry.signature?.status === "verified-market" || entry.signature?.status === "verified-author";
}

export function useOriginText(entry: InstalledEntry): { text: string; warn: boolean } | null {
  const text = useTranslation().settings.pluginHost.page;
  if (entry.source === "manual") return { text: text.sources.manual, warn: !isManualSignatureVerified(entry) };
  if (entry.source === "local") return { text: text.sources.local, warn: false };
  return entry.publisher ? { text: entry.publisher, warn: false } : null;
}

export function InstalledPluginRow({ entry, stale, onOpen, onAction, onRequestDisable }: {
  entry: InstalledEntry;
  stale: boolean;
  onOpen: (tab?: "overview" | "settings") => void;
  onAction: (action: RowAction) => void;
  onRequestDisable?: (entry: InstalledEntry) => boolean;
}) {
  const text = useTranslation().settings.pluginHost.page;
  const { status } = entry;
  const version = useVersionText(entry);
  const origin = useOriginText(entry);
  const dev = entry.plugin.source === "dev";
  const unseen = dev && !stale ? entry.plugin.devLog?.unseenErrors ?? 0 : 0;
  const open = (event: MouseEvent<HTMLElement>) => {
    if (!(event.target as Element).closest(INTERACTIVE)) onOpen();
  };
  const labelTone = status.dot === "bad" ? " plugin-row__state--bad" : status.dot === "wait" ? " plugin-row__state--wait" : "";
  return (
    <div className={`plugin-row${entry.enabled ? "" : " plugin-row--off"}`} data-plugin={entry.id} data-dot={status.dot} onClick={open}>
      <PluginLogo sources={entry.icons} title={entry.title} dim={status.dot !== "ok"}>
        <span className={`plugin-icon__dot plugin-icon__dot--${status.dot}`} />
      </PluginLogo>
      <div className="plugin-row__main">
        <div className="plugin-row__line">
          <button className="plugin-row__name" type="button" title={entry.title} onClick={() => onOpen()}>{entry.title}</button>
          {unseen > 0 ? <span className="plugin-row__dev-dot" role="img" data-dev-unseen={unseen} aria-label={text.devTools.unseen(unseen)} title={text.devTools.unseen(unseen)} /> : null}
          {entry.source === "official" ? <OfficialMark /> : null}
          {entry.source === "manual" ? (
            isManualSignatureVerified(entry)
              ? <span className="plugin-badge plugin-badge--new" data-badge="signed">{text.badges.signed}</span>
              : <span className="plugin-badge plugin-badge--warn" data-badge="unverified">{text.badges.unverified}</span>
          ) : null}
          {entry.plugin.tier === "restricted" ? <span className="plugin-badge" data-badge="restricted">{text.badges.restricted}</span> : null}
          {entry.setup ? <button className="plugin-badge plugin-badge--setup" type="button" data-badge="setup" title={text.setup.badgeTitle} onClick={() => onOpen("settings")}>{text.badges.setup}</button> : null}
          {version ? <span className={`plugin-row__version${version.strong ? " plugin-row__version--strong" : ""}`} title={version.text}>{version.text}</span> : null}
          {status.label ? <span className={`plugin-row__state${labelTone}`}>· {text.labels[status.label]}</span> : null}
        </div>
        {entry.description ? <p className="plugin-row__desc">{entry.description}</p> : null}
        {entry.places.length > 0 || origin ? (
          <div className="plugin-row__facts">
            <PluginPlaceTags entry={entry} stale={stale} onOpenSettings={() => onOpen("settings")} />
            {origin ? <span className={`plugin-row__origin${origin.warn ? " plugin-row__origin--warn" : ""}`} data-origin={entry.source}>{entry.places.length > 0 ? "· " : ""}{origin.text}</span> : null}
          </div>
        ) : null}
        {entry.setup ? <PluginSetupNote setup={entry.setup} onOpenSettings={() => onOpen("settings")} /> : null}
        <PluginRowNotes status={status} onAction={onAction} />
        {dev ? <PluginDevTools entry={entry} stale={stale} onAction={onAction} /> : null}
      </div>
      <div className="plugin-row__aside">
        {entry.settings === false ? null : (
          <button className="plugin-icon-btn" type="button" title={text.actions.settings} aria-label={text.actions.settings} data-action="open-settings" onClick={() => onOpen("settings")}>
            <Settings size={15} strokeWidth={2} aria-hidden="true" />
          </button>
        )}
        <PluginMenu label={text.moreActions} items={rowMenu(entry, stale, text, onAction)} />
        <PluginEnableSwitch entry={entry} stale={stale} onRequestDisable={onRequestDisable} />
      </div>
    </div>
  );
}
