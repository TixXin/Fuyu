import type { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { MarketViewRequest } from "../../../src/desktop/ui/windows/settings/pluginPageHandoff";

interface MigrationCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
  opened: string[];
  takeMarketViewRequest: () => MarketViewRequest | null;
  text: (typeof TRANSLATIONS)["en"]["settings"]["pluginHost"]["page"]["migration"];
  stagedText: (typeof TRANSLATIONS)["en"]["settings"]["pluginHost"]["page"]["stagedMigration"];
  builtinName: string;
}

export async function checkMigration({ check, click, within, opened, takeMarketViewRequest, text, stagedText, builtinName }: MigrationCheckTools) {
  check(within("migration", "[data-banner='migration']")?.querySelector("[data-v2-official='dev.focusd.countdown'] [data-action='migration-get']"), "Migration: old official plugins not yet installed offer an install button");
  await click(within("migration", "[data-action='migration-get']"));
  check(opened.includes("migration:pluginMarket") && takeMarketViewRequest()?.detail === "@fuyu/countdown", "which opens that plugin in the market");
  const legacy = (id: string) => within("migration", `[data-v2-other='${id}']`);
  check(legacy("io.github.someone.battery")?.querySelector(".plugin-migration__state--ok")?.textContent === text.switched && !legacy("io.github.someone.battery")?.querySelector("[data-action='migration-get']"), "Migration: a third-party old plugin whose new version is installed shows it has switched");
  check(legacy("io.github.someone.timesync")?.textContent!.includes(text.ready), "a third-party old plugin whose new version is in the market says so");
  await click(legacy("io.github.someone.timesync")?.querySelector("[data-action='migration-get']"));
  check(takeMarketViewRequest()?.detail === "@someone/timesync", "and its install button opens that new version in the market");
  check(legacy("com.example.custom")?.querySelector(".plugin-migration__state")?.textContent === text.unlisted && !legacy("com.example.custom")?.querySelector("[data-action='migration-get']"), "a third-party old plugin with no new version in the market says the market has none, without an install button");
  check(!within("normal", "[data-banner='migration']"), "The migration card only shows while it is pending");

  const stagedRow = within("migration", "[data-staged-migrations] [data-staged-plugin='@fuyu/base-desktop-widgets']");
  check(
    Boolean(stagedRow)
      && Boolean(stagedRow?.textContent?.includes(stagedText.status(builtinName)))
      && !within("migration", ".plugin-row[data-plugin='@fuyu/base-desktop-widgets']")
      && !stagedRow?.querySelector(".settings-switch")
      && !within("normal", "[data-staged-migrations]"),
    "Stage-1 builtin migration target renders in Installed plugins as a distinct prepared row without an ordinary enable switch",
  );
  await click(stagedRow?.querySelector("[data-action='manage-staged-builtin']"));
  check(opened.includes("migration:appearance"), "Manage on a stage-1 migration row in Installed plugins jumps to the built-in settings page");
}
