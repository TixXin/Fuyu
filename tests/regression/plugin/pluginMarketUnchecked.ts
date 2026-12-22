import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { PluginBundleModal } from "../../../src/desktop/ui/windows/settings/PluginBundleModal";
import type { InstalledEntry } from "../../../src/desktop/ui/windows/settings/pluginEntries";
import { PluginMarketUpdates } from "../../../src/desktop/ui/windows/settings/PluginMarketUpdates";
import { PluginUpdatesBanner } from "../../../src/desktop/ui/windows/settings/PluginUpdatesBanner";
import { MARKET_BUNDLES, MARKET_PLUGINS } from "./pluginMarketFixtures";
import { locale, market } from "./pluginPageMocks";

interface UncheckedTools {
  check: (condition: unknown, message: string) => void;
  settle: () => Promise<void>;
}

export async function checkUncheckedBatches({ check, settle }: UncheckedTools) {
  const many = TRANSLATIONS[locale].settings.pluginHost.marketPage.confirm.revocationsUncheckedMany;
  const notify = MARKET_PLUGINS.find((plugin) => plugin.name === "@fuyu/github-notify")!;
  const updates = [notify, { ...notify, name: "@fuyu/github-notify-2" }];
  const entries = updates.map((plugin) => ({ id: plugin.name, title: plugin.name, market: plugin, status: { note: null, extra: [] } }) as unknown as InstalledEntry);
  const noop = () => undefined;
  const batches: [string, ReactNode][] = [
    ["a bundle", createElement(PluginBundleModal, { bundle: MARKET_BUNDLES.find((bundle) => bundle.id === "starter")!, plugins: MARKET_PLUGINS, onClose: noop })],
    ["Update all in the market", createElement(PluginMarketUpdates, { updates, handlers: { onOpen: noop, onInstall: noop } })],
    ["Update all on the plugins page", createElement(PluginUpdatesBanner, { entries, live: true, onUpdate: noop })],
  ];
  const host = document.createElement("section");
  host.className = "gallery__stage settings-stage";
  host.style.width = "340px";
  document.body.append(host);
  try {
    for (const [name, node] of batches) {
      for (const warning of ["network", null] as const) {
        market.revocationWarning = warning;
        const root = createRoot(host);
        await act(async () => { root.render(createElement(I18nProvider, null, node)); });
        await settle();
        const note = host.querySelector<HTMLElement>("[data-callout='revocations-unchecked']");
        if (warning) {
          check(note && many && note.textContent === many, `While the revocation list is out of reach, ${name} says these versions could not be checked`);
          const title = host.querySelector(".plugin-banner__title");
          if (title) check(note && Math.abs(note.getBoundingClientRect().left - title.getBoundingClientRect().left) < 1, `The note in ${name} lines up with the banner's text`);
          check(note && note.scrollWidth <= note.clientWidth + 1, `The note in ${name} does not spill out at 340 px`);
        } else check(!note, `No such note in ${name} while the list is fine`);
        await act(async () => { root.unmount(); });
      }
    }
  } finally {
    market.revocationWarning = null;
    host.remove();
  }
}
