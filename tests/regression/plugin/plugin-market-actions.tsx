import { act, StrictMode, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { locale, marketSnapshot } from "./pluginPageMocks";
import { marketActions, seedMarketActions } from "./marketActionMocks";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";

const { PluginMarketView } = await import("../../../src/desktop/ui/windows/settings/PluginMarketView");
const { ActionImportDialog } = await import("../../../src/desktop/ui/features/actions/settings/ActionImportDialog");

const text = TRANSLATIONS[locale].settings.pluginHost.marketPage.actions;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 80) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const gallery = document.getElementById("gallery")!;
const results = document.getElementById("results")!;
const click = (element: Element | null | undefined) => act(async () => { if (!element) throw new Error("missing element to click"); (element as HTMLElement).click(); });
const press = (element: Element, key: string) => act(async () => { element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });
const type = async (input: HTMLInputElement, value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setter.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
};
const waitFor = async <T,>(find: () => T | null | undefined | false, what: string): Promise<T> => {
  for (let i = 0; i < 60; i += 1) {
    const found = find();
    if (found) return found;
    await settle(50);
  }
  throw new Error(`timed out waiting for ${what}`);
};

async function mount(key: string, title: string, node: ReactNode, narrow = false) {
  const host = document.createElement("section");
  host.className = `gallery__stage settings-stage${narrow ? " gallery__stage--narrow" : ""}`;
  host.dataset.stage = key;
  const heading = document.createElement("h2");
  heading.className = "gallery__title";
  heading.textContent = title;
  const body = document.createElement("div");
  host.append(heading, body);
  gallery.append(host);
  const root = createRoot(body);
  await act(async () => { root.render(<StrictMode><I18nProvider>{node}</I18nProvider></StrictMode>); });
  await settle(120);
  return { stage: host, unmount: async () => { await act(async () => root.unmount()); host.remove(); } };
}

function LiveMarket() {
  const [snapshot, setSnapshot] = useState(marketSnapshot);
  return <PluginMarketView host="open" followRequests={false} snapshot={snapshot} onReload={() => setSnapshot(marketSnapshot())} />;
}

const status = (stage: ParentNode, id: string) => stage.querySelector<HTMLElement>(`[data-market-action='${id}']`)?.dataset.status;
const openDetail = async (stage: ParentNode, id: string) => {
  await click(stage.querySelector(`[data-market-action='${id}'] [data-action='action-market-open']`));
  return waitFor(() => document.querySelector<HTMLElement>(`[data-action-market-detail='${id}'][data-phase='ready']`), `the detail of ${id}`);
};
const closeDetail = async (dialog: HTMLElement) => {
  await click(dialog.querySelector("[data-action='close']"));
  await waitFor(() => !document.querySelector("[data-action-market-detail]"), "the detail to close");
};

try {
  seedMarketActions();
  const browse = await mount("actions", locale === "en" ? "Market: actions" : "市场：动作", <LiveMarket />);
  const { stage } = browse;
  const chip = stage.querySelector<HTMLElement>("[data-market-category='@actions']");
  check(chip?.textContent?.includes(text.chip) && chip.textContent.includes("5"), "The market toolbar has an Actions chip with the number of listed actions");
  check(!stage.querySelector("[data-market-action]"), "Actions stay out of the plugin grid until the chip is picked");
  await click(chip);
  check(stage.querySelectorAll("[data-market-action]").length === 5 && !stage.querySelector("[data-market-plugin]"), "Picking the chip shows the action cards instead of plugins");
  check(
    status(stage, "@someone/gh-search") === "install" && status(stage, "@fuyu/baidu") === "update" && status(stage, "@someone/wiki") === "revoked" && status(stage, "@someone/translate") === "other" && status(stage, "@someone/future") === "blocked",
    "Each card says whether the action can be installed, updated, is revoked, clashes with a local copy or needs a newer Fuyu",
  );
  check(stage.querySelector("[data-market-action='@someone/wiki']")?.textContent?.includes(text.revoked), "A revoked installed action says so on its card");

  const search = stage.querySelector<HTMLInputElement>(".market-toolbar input")!;
  await type(search, "github");
  check(stage.querySelectorAll("[data-market-action]").length === 1 && status(stage, "@someone/gh-search") === "install", "Searching inside Actions narrows the cards");
  await type(search, "zzzz");
  check(stage.querySelector("[data-market-actions-empty]")?.textContent?.includes(text.noMatch), "A search with no action says so");
  await type(search, "");

  const install = await openDetail(stage, "@someone/gh-search");
  check(install.querySelector("[data-summary='low']"), "The detail shows what the action will do with its risk");
  check(install.querySelectorAll("[data-steps-read-only] .actions-steps > li").length === 2 && !install.querySelector(".actions-add-step"), "The detail lists every step, read-only");
  check(install.querySelectorAll("[data-surfaces] .actions-tag").length === 2, "The detail lists where the action shows up");
  check(install.querySelector("[data-action='install']")?.textContent === text.install, "An action not installed offers Install");
  await click(install.querySelector("[data-action='install']"));
  await waitFor(() => install.querySelector("[data-note='installed']"), "the installed note");
  check(marketActions.calls.includes("install:@someone/gh-search@1.0.0"), "Install asks market/v1.installAction for the offered version");
  check(!install.querySelector("[data-action='install']") && install.querySelector("[data-action='uninstall']"), "After installing the detail offers Uninstall instead");
  await closeDetail(install);
  check(status(stage, "@someone/gh-search") === "installed", "The card turns to installed after the market reloads");

  const update = await openDetail(stage, "@fuyu/baidu");
  check(update.querySelector("[data-action='install']")?.textContent === text.update("1.1.0"), "An installed action with a newer version offers the update");
  check(update.querySelector("[data-note='fresh']") && update.querySelectorAll("[data-versions] li").length === 2 && update.querySelector("[data-versions]")?.textContent?.includes(text.urgent), "A fresh version explains the cooldown and the version list marks the security fix");
  await press(update, "Escape");
  await waitFor(() => !document.querySelector("[data-action-market-detail]"), "Escape to close the detail");
  check(true, "Escape closes the detail");

  const revoked = await openDetail(stage, "@someone/wiki");
  check(revoked.querySelector("[data-warning='revoked']")?.textContent?.includes(locale === "en" ? "Sent the selection to another site" : "把选中的文字发到了别的网站"), "A revoked action explains why it was turned off");
  check(!revoked.querySelector("[data-action='install']") && revoked.querySelector("[data-action='uninstall']"), "A revoked version cannot be installed again, only removed");
  await click(revoked.querySelector("[data-action='uninstall']"));
  await waitFor(() => marketActions.calls.includes("uninstall:@someone/wiki") && revoked.querySelector("[data-action='install']"), "uninstalling the revoked action");
  check(true, "Uninstall asks market/v1.uninstallAction");
  await closeDetail(revoked);

  const other = await openDetail(stage, "@someone/translate");
  check(other.querySelector("[data-warning='other']")?.textContent?.includes(text.replaceOther), "A local copy with the same id is named before it is replaced");
  await closeDetail(other);

  marketActions.failDetails.add("@someone/future");
  await click(stage.querySelector("[data-market-action='@someone/future'] [data-action='action-market-open']"));
  const failed = await waitFor(() => document.querySelector<HTMLElement>("[data-action-market-detail='@someone/future'][data-phase='failed']"), "the failed detail");
  check(failed.querySelector("[data-load-failed]")?.textContent?.includes(text.loadFailed), "A file that cannot be read says so and offers a retry");
  marketActions.failDetails.clear();
  await click(failed.querySelector("[data-action='reload']"));
  await waitFor(() => failed.dataset.phase === "ready", "the retry");
  check(failed.querySelector("[data-note='blocked']") && !failed.querySelector("[data-action='install']"), "An action that needs a newer Fuyu shows its steps but no Install");
  await closeDetail(failed);

  seedMarketActions();
  marketActions.available = false;
  const off = await mount("actions-off", "actions-off", <LiveMarket />);
  await click(off.stage.querySelector("[data-market-category='@actions']"));
  check(off.stage.querySelector("[data-actions-off]")?.textContent === text.actionsOff, "With the Actions feature off the market says installing needs it on");
  const offDetail = await openDetail(off.stage, "@someone/gh-search");
  check(offDetail.querySelector("[data-note='actions-off']") && !offDetail.querySelector("[data-action='install']"), "…and the detail offers no Install");
  await closeDetail(offDetail);
  await off.unmount();

  seedMarketActions();
  let dismissed = 0;
  const link = await mount("install-link", "install-link", <ActionImportDialog offer={{ kind: "install", id: "@someone/gh-search" }} busy={false} failure={null} onAccept={() => undefined} onDismiss={() => (dismissed += 1)} />);
  const linked = await waitFor(() => link.stage.querySelector<HTMLElement>("[data-action-market-detail='@someone/gh-search'][data-phase='ready']"), "the install link detail");
  check(linked.querySelector("[data-action='install']") && linked.querySelector("[data-steps-read-only]"), "A fuyu://action/install link opens the market detail with its steps and Install");
  await click(linked.querySelector("[data-action='close']"));
  check(dismissed === 1, "Closing it dismisses the link");
  await link.unmount();

  seedMarketActions();
  const narrow = await mount("narrow", locale === "en" ? "Narrow window" : "窄窗口", <LiveMarket />, true);
  await click(narrow.stage.querySelector("[data-market-category='@actions']"));
  const overflow = [...narrow.stage.querySelectorAll<HTMLElement>("[data-market-action]")].filter((card) => card.scrollWidth > card.clientWidth + 1);
  check(overflow.length === 0, "Action cards fit a narrow window");

  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
