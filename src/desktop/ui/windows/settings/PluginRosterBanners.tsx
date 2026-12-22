import { useState } from "react";
import { LoaderCircle, MonitorSmartphone, SlidersHorizontal } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { dismissRosterItems, keepLocalConfig, settleDifferences, type RosterItem } from "../../lib/plugin-roster/roster";
import { loadRoster, loadRosterLocal, saveRoster, saveRosterLocal } from "../../lib/plugin-roster/storage";
import { PluginBanner } from "./PluginPageBanners";
import { marketClient } from "./pluginMarketActions";
import { localized } from "./pluginMarketModel";
import { applyRosterConfig, installRosterItem, planMissing, RosterWriteError, writeFailure, type RosterClients } from "./pluginRosterModel";
import { addressMoves } from "../../utils/pluginConfigMerge.mjs";
import { rosterConfigClient, usePluginRoster } from "./usePluginRoster";
import { usePluginMarketCatalog } from "./usePluginMarketCatalog";

const clients: RosterClients = {
  getConfig: (id) => rosterConfigClient.get({ id }),
  setConfig: (id, values) => rosterConfigClient.set({ id, values: values as Parameters<typeof rosterConfigClient.set>[0]["values"] }),
  install: (name) => marketClient.installMarket({ name }),
  setEnabled: (id, enabled) => marketClient.setEnabled({ id, enabled }),
};

type Listed = { ids: readonly string[]; agreed: boolean };

type Failure = { detail: string; retry: RosterItem[]; listed: Listed };

type Busy = { kind: "install" | "settings"; done: number; total: number };

export function PluginRosterBanners({ onOpenMarket }: { onOpenMarket?: (name: string) => void }) {
  const text = useTranslation().settings.pluginHost.page.banners.roster;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const catalog = usePluginMarketCatalog(true);
  const { snapshot } = catalog;
  const { gaps, installed, plans, reload } = usePluginRoster(snapshot);
  const [busy, setBusy] = useState<Busy | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  if (!snapshot) return null;

  const titleOf = (id: string) => localized(snapshot.plugins.find((plugin) => plugin.name === id)?.displayName ?? snapshot.installed.find((plugin) => plugin.id === id)?.displayName, locale, id);
  const names = (items: readonly RosterItem[]) => items.map((item) => titleOf(item.id)).join(locale === "en" ? ", " : "、");
  const plan = planMissing(gaps.missing, snapshot.plugins, snapshot.updatedAt !== null);
  const tooLarge = gaps.missing.filter((item) => item.configOmitted === "tooLarge");
  const spinner = <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" />;

  const noteFailure = (failed: readonly string[], retry: RosterItem[], listed: Listed = { ids: [], agreed: false }) =>
    setFailure(failed.length > 0 ? { detail: failed.join(locale === "en" ? "; " : "；"), retry, listed } : null);

  const installAll = async () => {
    setFailure(null);
    setBusy({ kind: "install", done: 0, total: plan.install.length });
    const failed: string[] = [];
    const unwritten: RosterItem[] = [];
    try {
      const fresh = snapshot.updatedAt === null ? await marketClient.refresh() : snapshot;
      const ready = planMissing(gaps.missing, fresh.plugins, true).install;
      for (const [index, item] of ready.entries()) {
        setBusy({ kind: "install", done: index, total: ready.length });
        await installRosterItem(clients, item).catch((error: unknown) => {
          failed.push(`${titleOf(item.id)}: ${writeFailure(error, errorText, text.nothingWritten)}`);
          if (error instanceof RosterWriteError) unwritten.push(item);
        });
      }
    } catch (error) {
      failed.push(errorText(error));
    }
    catalog.reload();
    noteFailure(failed, unwritten);
    setBusy(null);
  };

  const dismissMissing = () => saveRosterLocal(dismissRosterItems(loadRosterLocal(), [...gaps.missing, ...gaps.manual].map((item) => item.id)));

  const keepMine = (items: readonly RosterItem[], plugins = installed) => {
    saveRosterLocal(settleDifferences(loadRosterLocal(), items, plugins));
    saveRoster(keepLocalConfig(loadRoster(), plugins, items.map((item) => item.id)));
  };

  const takeTheirs = async (listed: Listed, items: readonly RosterItem[] = gaps.differing) => {
    setFailure(null);
    const failed: string[] = [];
    const applied: RosterItem[] = [];
    const unwritten: RosterItem[] = [];
    const ids = items.map((item) => item.id);
    for (const [index, item] of items.entries()) {
      setBusy({ kind: "settings", done: index, total: ids.length });
      const running = installed.find((plugin) => plugin.id === item.id)?.enabled === true;
      const shown = listed.ids.includes(item.id);
      await applyRosterConfig(clients, item, running, listed.agreed && shown).then(
        (left) => {
          if (left.length === 0 || shown) applied.push(item);
        },
        (error: unknown) => {
          failed.push(`${titleOf(item.id)}: ${writeFailure(error, errorText, text.nothingWritten)}`);
          unwritten.push(item);
        },
      );
    }
    const now = await Promise.all(installed.map(async (plugin) => (ids.includes(plugin.id) ? { ...plugin, config: (await clients.getConfig(plugin.id).catch(() => null))?.values ?? plugin.config } : plugin)));
    keepMine(applied, now);
    reload();
    catalog.reload();
    noteFailure(failed, unwritten, listed);
    setBusy(null);
  };

  const setAgain = gaps.missing.filter((item) => item.configLocal);
  const only = (values: Record<string, unknown>, keys: readonly string[]) => Object.fromEntries(keys.map((key) => [key, values[key]]));
  const comma = locale === "en" ? ", " : "、";
  const word = (value: string | null) => (value === "true" ? text.on : value === "false" ? text.off : value || text.noAddress);
  const held = plans.filter(({ keys }) => keys.length > 0);
  const heldIds = held.map(({ item }) => item.id);
  const kept = plans.filter((plan) => plan.kept.length > 0);
  const heldRows = held.map(({ item, keys, here, there }) => {
    const rows = addressMoves(only(here, keys), only(there, keys), true);
    const secure = rows.filter((row) => row.weaker).map(({ key, current, value }) => `${key} ${word(current)} → ${word(value)}`);
    const addresses = rows.filter((row) => !row.weaker).map(({ current, value }) => `${current || text.noAddress} → ${value || text.noAddress}`);
    return { title: titleOf(item.id), secure, addresses: rows.length === 0 ? [keys.join(", ")] : addresses };
  });
  const heldText = (kind: "secure" | "addresses") => heldRows.filter((row) => row[kind].length > 0).map((row) => `${row.title} ${row[kind].join(comma)}`).join(locale === "en" ? "; " : "；");
  const heldAddresses = heldText("addresses");
  const heldSecure = heldText("secure");

  const missingCount = gaps.missing.length + gaps.manual.length;
  return (
    <>
      {missingCount > 0 ? (
        <PluginBanner
          name="roster-missing"
          tone="info"
          icon={<MonitorSmartphone size={16} strokeWidth={2.2} />}
          title={text.missing(missingCount)}
          actions={
            <>
              {plan.install.length > 0 ? (
                <button className="plugin-btn plugin-btn--primary" type="button" data-action="roster-install" disabled={busy !== null} onClick={() => void installAll()}>
                  {busy?.kind === "install" ? <>{spinner}{text.installing(busy.done + 1, busy.total)}</> : text.installAll(plan.install.length)}
                </button>
              ) : null}
              {plan.review.length > 0 && onOpenMarket ? (
                <button className="plugin-btn" type="button" data-action="roster-review" disabled={busy !== null} onClick={() => onOpenMarket(plan.review[0].id)}>{text.openMarket}</button>
              ) : null}
              <button className="plugin-btn plugin-btn--ghost" type="button" data-action="roster-dismiss" disabled={busy !== null} onClick={dismissMissing}>{text.dismiss}</button>
            </>
          }
        >
          {plan.install.length > 0 ? <span data-roster="install">{text.installBody(names(plan.install))} </span> : null}
          {plan.review.length > 0 ? <span data-roster="review">{text.review(names(plan.review))} </span> : null}
          {plan.unavailable.length > 0 ? <span data-roster="unavailable">{text.unavailable(names(plan.unavailable))} </span> : null}
          {gaps.manual.length > 0 ? <span data-roster="manual">{text.manual(names(gaps.manual))} </span> : null}
          {tooLarge.length > 0 ? <span data-roster="too-large">{text.tooLarge(names(tooLarge))} </span> : null}
          {setAgain.length > 0 ? <span data-roster="set-again">{text.setAgain(setAgain.map((item) => `${titleOf(item.id)} (${item.configLocal?.join(", ")})`).join(locale === "en" ? "; " : "；"))} </span> : null}
        </PluginBanner>
      ) : null}
      {gaps.differing.length > 0 ? (
        <PluginBanner
          name="roster-settings"
          tone="info"
          icon={<SlidersHorizontal size={16} strokeWidth={2.2} />}
          title={text.settings(gaps.differing.length)}
          actions={
            <>
              <button className="plugin-btn plugin-btn--primary" type="button" data-action="roster-use-theirs" disabled={busy !== null} onClick={() => void takeTheirs({ ids: heldIds, agreed: false })}>
                {busy?.kind === "settings" ? <>{spinner}{text.applying}</> : text.useTheirs}
              </button>
              {held.length > 0 ? <button className="plugin-btn" type="button" data-action="roster-move-addresses" disabled={busy !== null} onClick={() => void takeTheirs({ ids: heldIds, agreed: true })}>{heldSecure ? text.moveAll : text.moveAddresses}</button> : null}
              <button className="plugin-btn plugin-btn--ghost" type="button" data-action="roster-keep-mine" disabled={busy !== null} onClick={() => { setFailure(null); keepMine(gaps.differing); }}>{text.keepMine}</button>
            </>
          }
        >
          {text.settingsBody(names(gaps.differing))}
          {heldAddresses ? <span data-roster="held"> {text.held(heldAddresses)}</span> : null}
          {heldSecure ? <span data-roster="held-secure"> {text.heldSecure(heldSecure)}</span> : null}
          {kept.length > 0 ? <span data-roster="set-again"> {text.setAgain(kept.map((plan) => `${titleOf(plan.item.id)} (${plan.kept.join(", ")})`).join(locale === "en" ? "; " : "；"))}</span> : null}
        </PluginBanner>
      ) : null}
      {failure && busy === null ? (
        <PluginBanner
          name="roster-failed"
          tone="bad"
          icon={<SlidersHorizontal size={16} strokeWidth={2.2} />}
          title={text.failed}
          actions={
            <>
              {failure.retry.length > 0 ? <button className="plugin-btn" type="button" data-action="roster-retry" onClick={() => void takeTheirs(failure.listed, failure.retry)}>{text.retry}</button> : null}
              <button className="plugin-btn plugin-btn--ghost" type="button" data-action="roster-close-failed" onClick={() => setFailure(null)}>{text.closeFailed}</button>
            </>
          }
        >
          <span role="alert">{failure.detail}</span>
        </PluginBanner>
      ) : null}
    </>
  );
}
