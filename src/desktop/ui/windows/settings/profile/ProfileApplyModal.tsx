import { useMemo, useState } from "react";
import { FileDown, LoaderCircle, ShieldAlert, X } from "lucide-react";
import { useBuiltinPlugins } from "../../../features/plugin-kernel/useBuiltinPlugins";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { planIsEmpty, planProfile, settingChangeCount, type ProfilePlugin } from "../../../lib/profile/plan.ts";
import type { PendingProfile } from "../../../lib/profile/api.ts";
import { isBackupKey } from "../../../lib/settings-backup/backup.ts";
import { readString } from "../../../lib/storage.ts";
import { localized } from "../pluginMarketModel";
import { PluginMarketDialog } from "../PluginMarketDialog";
import { usePluginMarketCatalog } from "../usePluginMarketCatalog";
import { ProfilePluginNotes } from "./ProfilePluginNotes";
import { useProfilePluginConfigs } from "./useProfilePluginConfigs";
import { applyProfilePlan, applySteps, type ApplyOutcome } from "./applyProfile";
import "./ProfileApplyModal.css";

type Stage = { kind: "preview" } | { kind: "applying"; done: number } | { kind: "done"; outcome: ApplyOutcome };

export function ProfileApplyModal({ pending, onClose, onOpenMarket }: { pending: PendingProfile; onClose: () => void; onOpenMarket: () => void }) {
  const { backup, pluginHost } = useTranslation().settings;
  const text = backup.profile;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const builtins = useBuiltinPlugins();
  const { snapshot } = usePluginMarketCatalog(true);
  const [stage, setStage] = useState<Stage>({ kind: "preview" });
  const { profile } = pending;
  const [moved, setMoved] = useState<ReadonlySet<string>>(new Set());
  const pluginConfigs = useProfilePluginConfigs(profile);
  const platform = isMacOS ? "macos" : "windows";

  const plan = useMemo(
    () =>
      planProfile(profile, {
        platform,
        readSetting: readString,
        isSettingKey: isBackupKey,
        installed: snapshot?.installed ?? [],
        builtins: builtins ?? null,
        latestVersion: (id) => snapshot?.plugins.find((plugin) => plugin.name === id)?.install?.version ?? null,
        pluginConfigs: pluginConfigs ?? {},
      }),
    [profile, platform, snapshot, builtins, pluginConfigs],
  );
  const nameOf = (id: string) => localized(snapshot?.plugins.find((plugin) => plugin.name === id)?.displayName ?? snapshot?.installed.find((plugin) => plugin.id === id)?.displayName, locale, id);
  const names = (ids: readonly string[]) => ids.map(nameOf).join(locale === "en" ? ", " : "、");
  const total = applySteps(plan);
  const busy = stage.kind === "applying";
  const empty = planIsEmpty(plan);

  const apply = () => {
    setStage({ kind: "applying", done: 0 });
    void applyProfilePlan(plan, snapshot, errorText, (done) => setStage({ kind: "applying", done }), moved, pluginHost.page.banners.roster.nothingWritten).then((outcome) => setStage({ kind: "done", outcome }));
  };

  const toggleMoved = (id: string) =>
    setMoved((ids) => {
      const next = new Set(ids);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const pluginRow = (plugin: ProfilePlugin) => (
    <li key={plugin.id} className="profile-apply__item" data-profile-plugin={plugin.id}>
      <span className="profile-apply__name" title={plugin.id}>{nameOf(plugin.id)}</span>
      <span className="profile-apply__meta">
        {plugin.version ?? ""}
        {plan.newerMajor.includes(plugin.id) ? ` · ${text.newerMajor}` : ""}
        {plugin.enabled ? "" : ` · ${text.off}`}
      </span>
    </li>
  );

  const from = profile.from.app ? text.madeOn(profile.from.app, text.platforms[profile.from.platform] ?? profile.from.platform) : null;
  const notes = [
    plan.skipped.shortcuts > 0 ? text.skippedShortcuts(plan.skipped.shortcuts) : null,
    plan.skipped.storage.length > 0 ? text.skippedStorage(plan.skipped.storage.length) : null,
  ].filter((note): note is string => note !== null);

  return (
    <PluginMarketDialog label={text.title} size="small" busy={busy} onClose={onClose} data={{ "data-profile-apply": stage.kind }}>
      <div className="plugin-dialog__head">
        <span className="plugin-icon plugin-icon--lg" aria-hidden="true"><FileDown size={22} strokeWidth={1.8} /></span>
        <div className="plugin-dialog__heading">
          <span className="plugin-dialog__title market-dialog__title">{text.title}</span>
          <span className="plugin-dialog__sub profile-apply__source" title={pending.label}>{text.from(pending.label)}</span>
        </div>
        <div className="plugin-dialog__head-actions">
          <button className="plugin-icon-btn" type="button" disabled={busy} aria-label={text.close} title={text.close} onClick={onClose}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="plugin-dialog__body profile-apply">
        {from ? <p className="plugin-dialog__desc">{from}</p> : null}
        {stage.kind === "done" ? (
          <div className="profile-apply__result" role="status">
            <p>{text.done}</p>
            {stage.outcome.review.length > 0 ? (
              <p>
                {text.review(names(stage.outcome.review))}{" "}
                <button className="plugin-btn plugin-btn--ghost plugin-btn--sm" type="button" onClick={() => { onOpenMarket(); onClose(); }}>{text.openMarket}</button>
              </p>
            ) : null}
            {stage.outcome.unavailable.length > 0 ? <p>{text.unavailable(names(stage.outcome.unavailable))}</p> : null}
            {stage.outcome.kept.length > 0 ? <p data-profile-kept>{text.addressesKept(names(stage.outcome.kept))}</p> : null}
            {stage.outcome.failed.length > 0 ? <p className="profile-apply__error" role="alert">{text.failed(stage.outcome.failed.join(locale === "en" ? "; " : "；"))}</p> : null}
          </div>
        ) : empty ? (
          <p className="profile-apply__empty">{text.nothing}</p>
        ) : (
          <>
            {plan.install.length > 0 ? (
              <section className="profile-apply__group">
                <h3 className="profile-apply__heading">{text.install(plan.install.length)}</h3>
                <ul className="profile-apply__list">{plan.install.map(pluginRow)}</ul>
              </section>
            ) : null}
            {plan.manual.length > 0 ? (
              <section className="profile-apply__group">
                <h3 className="profile-apply__heading">{text.manual(plan.manual.length)}</h3>
                <p className="profile-apply__hint">{text.manualHint}</p>
                <ul className="profile-apply__list">{plan.manual.map(pluginRow)}</ul>
              </section>
            ) : null}
            <ul className="profile-apply__summary">
              {plan.switches.length > 0 ? <li>{text.switches(plan.switches.length)}<span className="profile-apply__detail">{plan.switches.map((item) => `${nameOf(item.id)} ${item.enabled ? text.on : text.off}`).join(locale === "en" ? ", " : "、")}</span></li> : null}
              {plan.configs.length > 0 ? <li>{text.pluginConfigs(plan.configs.length)}</li> : null}
              {plan.builtins.length > 0 ? <li>{text.builtins(plan.builtins.length)}</li> : null}
              {plan.settings.length > 0 ? <li>{text.settings(plan.settings.length, settingChangeCount(plan))}</li> : null}
              {plan.shortcuts.length > 0 ? <li>{text.shortcuts(plan.shortcuts.length)}</li> : null}
            </ul>
          </>
        )}
        {stage.kind === "done" ? null : <ProfilePluginNotes plan={plan} moved={moved} disabled={busy} nameOf={nameOf} onToggle={toggleMoved} />}
        {stage.kind === "preview" ? (
          <div className="profile-apply__notes">
            {notes.map((note) => <p key={note} className="profile-apply__hint">{note}</p>)}
            <p className="profile-apply__hint">{text.keeps}</p>
            <p className="profile-apply__warn"><ShieldAlert size={13} strokeWidth={2.2} aria-hidden="true" />{plan.skipped.signature ? text.signatureUnchecked : text.unsigned}</p>
          </div>
        ) : null}
      </div>
      <div className="plugin-dialog__foot profile-apply__foot">
        {stage.kind === "done" ? (
          <button className="plugin-btn plugin-btn--primary" type="button" data-autofocus onClick={onClose}>{text.close}</button>
        ) : (
          <>
            <button className="plugin-btn plugin-btn--ghost" type="button" disabled={busy} onClick={onClose}>{text.cancel}</button>
            <button className="plugin-btn plugin-btn--primary" type="button" data-profile-confirm disabled={busy || empty || pluginConfigs === null} onClick={apply}>
              {busy ? <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" /> : null}
              {busy ? text.applying(stage.done, total) : text.apply}
            </button>
          </>
        )}
      </div>
    </PluginMarketDialog>
  );
}
