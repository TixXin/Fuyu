import { act } from "react";
import { marketV1 } from "@fuyu/plugin-services";
import { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { PLUGIN_SURFACE_PREFS_KEY, savePluginSurfaceDemotion } from "../../../src/desktop/ui/lib/plugin-surface-prefs/storage";
import { notifyPluginSurfacePrefsChanged } from "../../../src/desktop/ui/lib/plugin-surface-prefs/usePluginSurfacePrefs";
import { locale, market, windowServices } from "./pluginPageMocks";
import { checkUncheckedBatches } from "./pluginMarketUnchecked";

interface UpdateCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  press: (element: Element, key: string) => Promise<void>;
  settle: () => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
  row: (key: string, id: string) => HTMLElement | null;
  rowAction: (key: string, id: string, action: string) => HTMLElement | null | undefined;
  dialog: (id: string) => HTMLElement | null;
}

export async function checkUpdates({ check, click, press, settle, within, row, rowAction, dialog }: UpdateCheckTools) {
  const surfaceText = TRANSLATIONS[locale].settings.pluginSurface;
  const updates = within("update", "[data-banner='updates']");
  check(updates?.textContent!.includes(locale === "en" ? "Pomodoro v1.1.0" : "番茄钟 v1.1.0") && row("update", "@fuyu/pomodoro")?.querySelector("[data-note='update']"), "Update: a banner names the update and the row carries it");
  await click(updates!.querySelector("[data-action='update-all']"));
  await settle();
  const bannerModal = document.querySelector<HTMLElement>("[data-install-modal='@fuyu/pomodoro']");
  check(bannerModal, "With one update the banner's button opens the same confirmation as the row");
  await press(bannerModal!, "Escape");

  savePluginSurfaceDemotion("@fuyu/pomodoro", { reason: "consecutive-dismissals", at: 1_700_000_000_000, count: 3 });
  notifyPluginSurfacePrefsChanged();
  try {
    await click(row("update", "@fuyu/pomodoro")?.querySelector(".plugin-row__name"));
    await settle();
    const pomodoro = dialog("@fuyu/pomodoro")!;
    check(pomodoro.querySelector("[data-plugin-window-rules='@fuyu/pomodoro']") && pomodoro.querySelector("[data-plugin-surface-prefs='@fuyu/pomodoro']"), "A plugin that opens windows and uses the island surface has its switches");
    check(pomodoro.textContent!.includes(surfaceText.holdLabel), "The island surface section includes the independent hold switch");
    check(!pomodoro.textContent!.includes(surfaceText.glowLabel), "Without a notch there is no notch switch");
    check(!pomodoro.textContent!.includes(surfaceText.elevatedLabel), "Undeclared elevated toggle stays hidden");
    check(!pomodoro.textContent!.includes(surfaceText.forceRevealLabel), "Undeclared force-reveal toggle stays hidden");
    const demotedBox = pomodoro.querySelector("[data-plugin-surface-demoted='@fuyu/pomodoro']");
    check(demotedBox && demotedBox.textContent!.includes(surfaceText.demotedReason(3)), "Auto-demotion reason is visible in the plugin surface section");
    await click(demotedBox?.querySelector("[data-action='restore-surface-lane']"));
    await settle();
    check(!pomodoro.querySelector("[data-plugin-surface-demoted='@fuyu/pomodoro']"), "Clicking restore clears the auto-demotion notice");
    const surfaceToggle = pomodoro.querySelector<HTMLInputElement>("[data-plugin-surface-prefs='@fuyu/pomodoro'] input[type='checkbox']");
    await click(surfaceToggle);
    await settle();
    check(!pomodoro.textContent!.includes(surfaceText.elevatedLabel), "Toggling surface does not reveal undeclared elevated switch");
    check(!pomodoro.textContent!.includes(surfaceText.forceRevealLabel), "Toggling surface does not reveal undeclared force-reveal switch");
    await press(pomodoro, "Escape");
  } finally {
    localStorage.removeItem(PLUGIN_SURFACE_PREFS_KEY);
    notifyPluginSurfacePrefsChanged();
  }

  const bannerText = TRANSLATIONS[locale].settings.pluginHost.page.banners;
  const paused = (key = "normal") => within(key, "[data-banner='auto-update-paused']");
  const pause = async (list: typeof market.autoUpdatePaused) => {
    market.autoUpdatePaused = list;
    await act(async () => { await windowServices.get(marketV1).setManualAllowed({ allowed: market.manualAllowed }); });
    await settle();
  };
  check(!paused(), "Paused updates: no banner while nothing needs attention");
  await pause([{ id: "official", name: "official", reason: "network", since: 1_700_000_000_000 }, { id: "team-0123456789abcdef", name: "Acme", reason: "bad-signature", since: 1_700_000_000_000 }]);
  check(paused()?.textContent!.includes(bannerText.autoUpdatePaused) && paused()?.textContent!.includes("Acme") && paused()?.textContent!.includes(bannerText.autoUpdatePausedManual), "Paused updates: one banner names each source and says updating by hand still works");
  const narrowPaused = paused("narrow-error");
  check(narrowPaused && narrowPaused.scrollWidth <= narrowPaused.clientWidth + 1, "The paused banner does not spill out sideways at 340 px");
  await pause([]);
  check(!paused(), "The banner goes away once updates resume");

  await click(rowAction("update", "@fuyu/pomodoro", "update"));
  await settle();
  const updateModal = document.querySelector<HTMLElement>("[data-install-modal='@fuyu/pomodoro']");
  check(updateModal, "Updating from the row asks for confirmation first");
  check(!updateModal?.querySelector("[data-callout='revocations-unchecked']"), "No revocation note while the list is fine");
  await press(updateModal!, "Escape");

  market.revocationWarning = "network";
  await pause([]);
  await click(rowAction("update", "@fuyu/pomodoro", "update"));
  await settle();
  const uncheckedModal = document.querySelector<HTMLElement>("[data-install-modal='@fuyu/pomodoro']");
  const unchecked = uncheckedModal?.querySelector<HTMLElement>("[data-callout='revocations-unchecked']");
  check(!paused() && unchecked?.textContent === TRANSLATIONS[locale].settings.pluginHost.marketPage.confirm.revocationsUnchecked, "While the list is out of reach the confirmation says so, before any banner shows");
  check(unchecked && unchecked.scrollWidth <= unchecked.clientWidth + 1, "The revocation note does not spill out sideways");
  await press(uncheckedModal!, "Escape");
  market.revocationWarning = null;
  await pause([]);
  await checkUncheckedBatches({ check, settle });
}
