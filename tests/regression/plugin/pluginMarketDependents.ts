import { act, createElement, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { PluginMarketView } from "../../../src/desktop/ui/windows/settings/PluginMarketView";
import { marketFixture, RSS_DETAILS } from "./pluginMarketFixtures";
import { market } from "./pluginPageMocks";

export async function checkMarketDependents({ check, click, press, settle, waitFor }: {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  press: (element: Element, key: string) => Promise<void>;
  settle: (ms?: number) => Promise<void>;
  waitFor: <T>(find: () => T | null | undefined, what: string) => Promise<T>;
}) {
  const baseSnapshot = marketFixture();
  const snapshot = {
    ...baseSnapshot,
    plugins: baseSnapshot.plugins.map((item) =>
      item.name === "@fuyu/rss"
        ? {
            ...item,
            install: {
              ...item.install!,
              confirmation: {
                ...item.install!.confirmation,
                requiredPlugins: ["@fuyu/weather"],
              },
            },
          }
        : item,
    ),
  };
  const previousDetails = market.details["@fuyu/rss"];
  market.details["@fuyu/rss"] = { ...RSS_DETAILS, enhances: { "@fuyu/weather": "^1.0.0" } };
  const host = document.createElement("section");
  host.className = "gallery__stage settings-stage";
  host.dataset.stage = "market-dependents-temp";
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => {
      root.render(createElement(StrictMode, null, createElement(I18nProvider, null, createElement(PluginMarketView, {
        host: "open",
        followRequests: false,
        snapshot,
        onRefresh: () => undefined,
      }))));
    });
    await settle(100);
    const rssCard = host.querySelector<HTMLElement>("[data-market-plugin='@fuyu/rss']");
    await click(rssCard?.querySelector("[data-action='market-install']"));
    const confirmModal = await waitFor(
      () => [...document.querySelectorAll<HTMLElement>("[data-install-modal='@fuyu/rss']")].pop() ?? null,
      "required plugins confirm modal",
    );
    check(
      Boolean(confirmModal.querySelector("[data-callout='required-plugins'] [data-required-plugin='@fuyu/weather']")),
      "Market install confirmation lists required plugins that will be installed together",
    );
    await press(confirmModal, "Escape");
    await settle(50);

    const beforeDetails = document.querySelectorAll("[data-market-detail-modal='@fuyu/rss']").length;
    await click(rssCard);
    const detailModal = await waitFor(() => {
      const list = [...document.querySelectorAll<HTMLElement>("[data-market-detail-modal='@fuyu/rss']")];
      return list.length > beforeDetails ? list[list.length - 1] : null;
    }, "enhances detail modal");
    await waitFor(() => detailModal.querySelector(".market-detail__aside"), "detail aside");
    check(
      detailModal.querySelector(".market-detail__aside")?.textContent?.includes("天气")
        || detailModal.querySelector(".market-detail__aside")?.textContent?.includes("Weather"),
      "Market detail aside displays plugins listed under fuyu.enhances",
    );
    await press(detailModal, "Escape");
    await settle(40);
  } finally {
    market.details["@fuyu/rss"] = previousDetails;
    await act(async () => root.unmount());
    host.remove();
  }
}
