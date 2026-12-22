import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import type { MarketCatalogPlugin } from "@fuyu/plugin-services";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { PluginBundleModal } from "../../../src/desktop/ui/windows/settings/PluginBundleModal";
import type { InstalledEntry } from "../../../src/desktop/ui/windows/settings/pluginEntries";
import { PluginMarketUpdates } from "../../../src/desktop/ui/windows/settings/PluginMarketUpdates";
import { PluginUpdatesBanner } from "../../../src/desktop/ui/windows/settings/PluginUpdatesBanner";
import { RevocationUncheckedNote } from "../../../src/desktop/ui/windows/settings/RevocationUncheckedNote";
import { MARKET_BUNDLES, MARKET_PLUGINS } from "./pluginMarketFixtures";
import { locale, market } from "./pluginPageMocks";

interface UncheckedTools {
  check: (condition: unknown, message: string) => void;
  settle: () => Promise<void>;
}

const TEAM = { id: "team-unchecked", name: "Acme" };
const noop = () => undefined;

export async function checkUncheckedBatches({ check, settle }: UncheckedTools) {
  const copy = TRANSLATIONS[locale].settings.pluginHost.marketPage.confirm;
  const bundle = MARKET_BUNDLES.find((item) => item.id === "starter")!;
  const notify = MARKET_PLUGINS.find((plugin) => plugin.name === "@fuyu/github-notify")!;
  const official = [notify, { ...notify, name: "@fuyu/github-notify-2" }];
  const board: MarketCatalogPlugin = { ...notify, name: "@acme/board", official: false, origin: TEAM };
  const team = [board, { ...board, name: "@acme/plain" }];
  const install = notify.install!;
  const leaning: MarketCatalogPlugin = { ...board, name: "@acme/leaning", installedVersion: null, install: { ...install, confirmation: { ...install.confirmation, requiredPlugins: [notify.name] } } };
  const members = MARKET_PLUGINS.filter((plugin) => bundle.members.some((member) => member.name === plugin.name));
  const entriesOf = (plugins: MarketCatalogPlugin[]) =>
    plugins.map((plugin) => ({ id: plugin.name, title: plugin.name, market: plugin, status: { note: null } }) as unknown as InstalledEntry);
  const inMarket = (updates: MarketCatalogPlugin[]) => createElement(PluginMarketUpdates, { updates, handlers: { onOpen: noop, onInstall: noop } });
  const onPage = (updates: MarketCatalogPlugin[]) => createElement(PluginUpdatesBanner, { entries: entriesOf(updates), live: true, onUpdate: noop });
  const batches: [string, ReactNode][] = [
    ["a bundle", createElement(PluginBundleModal, { bundle, plugins: MARKET_PLUGINS, onClose: noop })],
    ["Update all in the market", inMarket(official)],
    ["Update all on the plugins page", onPage(official)],
  ];
  const host = document.createElement("section");
  host.className = "gallery__stage settings-stage";
  host.style.width = "340px";
  document.body.append(host);
  const note = () => host.querySelector<HTMLElement>("[data-callout='revocations-unchecked']");
  const inTextColumn = (element: Element | null) => {
    const title = host.querySelector(".plugin-banner__title");
    return Boolean(element && title && Math.abs(element.getBoundingClientRect().left - title.getBoundingClientRect().left) < 1);
  };
  const show = async (node: ReactNode, warnings: { official?: "network"; team?: "network" }, look: () => void | Promise<void>) => {
    market.revocationWarning = warnings.official ?? null;
    market.sources = [{ id: TEAM.id, name: TEAM.name, revocationWarning: warnings.team ?? null } as unknown as (typeof market.sources)[number]];
    const root = createRoot(host);
    await act(async () => { root.render(createElement(I18nProvider, null, node)); });
    await settle();
    try {
      await look();
    } finally {
      await act(async () => { root.unmount(); });
    }
  };
  const before = { sources: market.sources, installed: { ...market.installed } };
  market.extraPlugins = [...members, ...official, ...team, leaning];
  try {
    for (const [name, node] of batches) {
      await show(node, { official: "network" }, () => {
        check(note()?.textContent === copy.revocationsUncheckedMany, `While the revocation list is out of reach, ${name} says these versions could not be checked`);
        if (host.querySelector(".plugin-banner")) check(inTextColumn(note()), `The note in ${name} lines up with the banner's text`);
        check(note()!.scrollWidth <= note()!.clientWidth + 1, `The note in ${name} does not spill out at 340 px`);
      });
      await show(node, { team: "network" }, () => check(!note(), `No such note in ${name} while only another source's list is out of reach`));
    }
    await show(inMarket(team), { official: "network" }, () => check(!note(), "Plugins from a team source are not marked when only the official list is out of reach"));
    await show(inMarket(team), { team: "network" }, () => check(note(), "Plugins from a team source are marked when that source's list is out of reach"));
    await show(createElement(RevocationUncheckedNote, { names: [leaning.name] }), { official: "network" }, () =>
      check(note()?.textContent === copy.revocationsUncheckedMany, "One plugin that brings another along speaks of several versions"));
    await show(createElement(RevocationUncheckedNote, { names: ["@acme/gone"] }), { official: "network" }, () =>
      check(!note(), "A plugin the market no longer lists is not taken for an official one"));
    await show(onPage(official), {}, async () => {
      const failing = Promise.reject(new Error("fetch failed: ECONNRESET"));
      failing.catch(noop);
      market.installHold = failing;
      await act(async () => { host.querySelector<HTMLElement>("[data-action='update-all']")!.click(); });
      await settle();
      check(inTextColumn(host.querySelector("[data-update-failures]")), "The list of failed updates lines up with the banner's text");
    });
  } finally {
    Object.assign(market, { revocationWarning: null, installHold: null, extraPlugins: [], ...before });
    host.remove();
  }
}
