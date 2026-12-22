import { act } from "react";
import { marketV1, pluginConfigV1 } from "@fuyu/plugin-services";
import type { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { ROSTER_KEY, ROSTER_LOCAL_KEY, type RosterItem } from "../../../src/desktop/ui/lib/plugin-roster/roster";
import { loadRoster, loadRosterLocal, saveRoster, saveRosterLocal } from "../../../src/desktop/ui/lib/plugin-roster/storage";
import { configCalls, keyHolders, market, otherConfigs, refusedFields, schema, windowServices } from "./pluginPageMocks";

interface RosterCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  settle: (ms?: number) => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
  text: (typeof TRANSLATIONS)["en"]["settings"]["pluginHost"]["page"]["banners"]["roster"];
}

const SYNCED: RosterItem[] = [
  { id: "@fuyu/countdown", source: "market", enabled: false, config: { city: "Hangzhou" } },
  { id: "@someone/stocks", source: "market", enabled: true, configOmitted: "tooLarge" },
  { id: "@someone/old", source: "market", enabled: true },
  { id: "@me/handmade", source: "manual", enabled: true },
];
const WEATHER: RosterItem = { id: "@fuyu/weather", source: "market", enabled: true, config: { unit: "fahrenheit" } };

export async function checkRoster({ check, click, settle, within, text }: RosterCheckTools) {
  const put = (items: RosterItem[]) => act(async () => saveRoster(items));
  const refresh = () => act(async () => { await windowServices.get(marketV1).setManualAllowed({ allowed: market.manualAllowed }); });
  const missing = (key = "normal") => within(key, "[data-banner='roster-missing']");
  const settings = () => within("normal", "[data-banner='roster-settings']");
  check(!missing() && !settings(), "Roster: with nothing synced or restored, no banner is shown");

  await put(SYNCED);
  await settle();
  check(missing()?.querySelector(".plugin-banner__title")?.textContent === text.missing(4), "Roster: plugins another device has and this one lacks raise one banner, counted in its title");
  check(missing()?.querySelector("[data-action='roster-install']")?.textContent === text.installAll(2), "Only the ones the market can install directly are behind the install button");
  check(missing()?.querySelector("[data-roster='manual']")?.textContent!.includes("@me/handmade") && missing()?.querySelector("[data-roster='unavailable']") && missing()?.querySelector("[data-roster='too-large']"), "A file-installed plugin is only named, one this device cannot install is called out, and settings left behind for size are mentioned");
  const narrow = missing("narrow-error");
  check(narrow && narrow.scrollWidth <= narrow.clientWidth + 1, "The banner does not spill out sideways at 340 px");

  refusedFields.add("city");
  await click(missing()?.querySelector("[data-action='roster-install']"));
  await settle(200);
  const failed = () => within("normal", "[data-banner='roster-failed']");
  check(failed()?.querySelector("[role='alert']")?.textContent?.includes("city: disk full") && market.calls.some((call) => call.startsWith("install:@fuyu/countdown@")), "A plugin whose settings could not be written is installed, and the setting is named");
  refusedFields.clear();
  market.calls.length = 0;
  delete market.installed["@fuyu/countdown"];
  delete market.installed["@someone/stocks"];
  await refresh();
  await settle();
  await click(missing()?.querySelector("[data-action='roster-install']"));
  await settle(200);
  const seeded = configCalls.indexOf("set:@fuyu/countdown:{\"city\":\"Hangzhou\"}");
  const installedAt = market.calls.findIndex((call) => call.startsWith("install:@fuyu/countdown@"));
  check(seeded >= 0 && installedAt >= 0 && market.calls.indexOf("enabled:@fuyu/countdown=false") > installedAt, "Installing writes the plugin's settings, installs it from the market, then switches it off as on the other device");
  check(market.calls.some((call) => call.startsWith("install:@someone/stocks@")) && !market.calls.includes("enabled:@someone/stocks=false") && !market.calls.some((call) => call.startsWith("install:@someone/old@") || call.startsWith("install:@me/handmade@")), "The rest of the batch is installed too; nothing else is");
  check(missing()?.querySelector(".plugin-banner__title")?.textContent === text.missing(2) && !missing()?.querySelector("[data-action='roster-install']"), "What could not be installed stays listed, without an install button");

  await click(missing()?.querySelector("[data-action='roster-dismiss']"));
  await settle();
  check(!missing() && loadRosterLocal().dismissed.join() === "@me/handmade,@someone/old" && loadRoster().length === SYNCED.length, "Dismissing hides them on this device only; the roster itself is untouched");

  await put([WEATHER]);
  await settle();
  check(settings()?.querySelector(".plugin-banner__title")?.textContent === text.settings(1), "Roster: an installed plugin whose settings differ on the other device gets its own banner");
  await click(settings()?.querySelector("[data-action='roster-keep-mine']"));
  await settle();
  check(!settings() && loadRoster().find((item) => item.id === "@fuyu/weather")?.config?.unit === "celsius", "Keep mine puts this device's settings into the roster");

  await put([WEATHER]);
  await settle();
  check(!settings(), "The same difference is not raised again after the user has looked at it");
  await act(async () => saveRosterLocal({ seen: {}, dismissed: [] }));
  await settle();
  refusedFields.add("unit");
  await click(settings()?.querySelector("[data-action='roster-use-theirs']"));
  await settle(200);
  check(settings() && failed()?.querySelector("[role='alert']")?.textContent?.includes("unit: disk full") && loadRoster()[0].config?.unit === "fahrenheit" && !loadRosterLocal().settled, "A setting that could not be written is named, and the difference stays open");
  await click(within("narrow-error", "[data-action='roster-use-theirs']"));
  await settle(200);
  const tight = within("narrow-error", "[data-banner='roster-failed']");
  check(tight && tight.scrollWidth <= tight.clientWidth + 1 && [...tight.querySelectorAll("*")].every((node) => node.getBoundingClientRect().right <= tight.getBoundingClientRect().right + 1), "The failure and its buttons fit at 340 px");
  await click(tight?.querySelector("[data-action='roster-close-failed']"));
  await put([{ ...WEATHER, config: { unit: "celsius" } }]);
  await settle();
  check(!settings() && failed()?.textContent?.includes("unit: disk full"), "The failure stays on screen when the difference itself is gone");
  await click(failed()?.querySelector("[data-action='roster-retry']"));
  await settle(200);
  check(failed(), "A retry that fails again keeps the banner");
  refusedFields.clear();
  await click(failed()?.querySelector("[data-action='roster-retry']"));
  await settle(200);
  check(!failed() && configCalls[configCalls.length - 1] === "set:@fuyu/weather:{\"unit\":\"fahrenheit\"}", "Retrying writes the setting even though the difference is gone");
  await act(async () => { await windowServices.get(pluginConfigV1).set({ id: "@fuyu/weather", values: { unit: "celsius" } }); });
  await refresh();
  refusedFields.add("unit");
  await act(async () => saveRosterLocal({ seen: {}, dismissed: [] }));
  await put([WEATHER]);
  await settle();
  await click(settings()?.querySelector("[data-action='roster-use-theirs']"));
  await settle(200);
  await click(failed()?.querySelector("[data-action='roster-close-failed']"));
  await settle();
  check(!failed() && settings(), "The failure can be closed without losing the difference");
  refusedFields.clear();
  await put([WEATHER]);
  await settle();
  const before = configCalls.length;
  await click(settings()?.querySelector("[data-action='roster-use-theirs']"));
  await settle(200);
  check(configCalls.slice(before).join() === "set:@fuyu/weather:{\"unit\":\"fahrenheit\"}" && !market.calls.some((call) => call.startsWith("enabled:@fuyu/weather=")), "Use those settings changes just the differing field through the plugin's form, with no restart");
  check(!settings() && !failed(), "and the banner goes away");

  otherConfigs["@someone/clock"] = { server: "https://mine.example" };
  keyHolders.add("@someone/clock");
  await put([{ id: "@someone/clock", source: "market", enabled: true, config: { server: "https://theirs.example" } }]);
  await settle();
  const held = settings()?.querySelector("[data-roster='held']")?.textContent ?? "";
  check(held.includes("https://mine.example → https://theirs.example"), "A plugin with a stored key shows both addresses before anything changes");
  const calls = configCalls.length;
  await click(settings()?.querySelector("[data-action='roster-use-theirs']"));
  await settle(200);
  check(configCalls.length === calls && !settings(), "Using the other device's settings leaves the address here alone");
  await act(async () => saveRosterLocal({ seen: {}, dismissed: [] }));
  await put([{ id: "@someone/clock", source: "market", enabled: true, config: { server: "https://theirs.example" } }]);
  await settle();
  await click(settings()?.querySelector("[data-action='roster-move-addresses']"));
  await settle(200);
  check(configCalls.slice(calls).join() === "set:@someone/clock:{\"server\":\"https://theirs.example\"}", "The address changes only through its own button");
  const fields = schema.properties as Record<string, object>;
  fields.gateway = { type: "string" };
  otherConfigs["@someone/clock"] = { server: "https://mine.example" };
  keyHolders.delete("@someone/clock");
  keyHolders.add("@fuyu/weather");
  await act(async () => { await windowServices.get(pluginConfigV1).set({ id: "@fuyu/weather", values: { gateway: "a.example" } }); });
  await act(async () => saveRosterLocal({ seen: {}, dismissed: [] }));
  await put([{ ...WEATHER, config: { gateway: "b.example" } }, { id: "@someone/clock", source: "market", enabled: true, config: { server: "https://theirs.example" } }]);
  await refresh();
  await settle();
  refusedFields.add("server");
  await click(settings()?.querySelector("[data-action='roster-move-addresses']"));
  await settle(200);
  check(configCalls[configCalls.length - 1] === 'set:@fuyu/weather:{"gateway":"b.example"}' && failed()?.textContent?.includes("server: disk full"), "The listed address changes and the plugin that failed is named");
  refusedFields.clear();
  keyHolders.add("@someone/clock");
  const retried = configCalls.length;
  await click(failed()?.querySelector("[data-action='roster-retry']"));
  await settle(200);
  check(configCalls.length === retried && settings()?.querySelector("[data-roster='held']")?.textContent?.includes("https://mine.example → https://theirs.example"), "A retry does not move an address that was not listed when the user agreed; it is listed now");
  await put([{ ...WEATHER, config: { gateway: "c.example", unit: "celsius" } }]);
  await settle();
  refusedFields.add("unit");
  const together = configCalls.length;
  await click(settings()?.querySelector("[data-action='roster-move-addresses']"));
  await settle(200);
  check(configCalls.length === together && failed()?.querySelector("[role='alert']")?.textContent?.includes(`disk full${text.nothingWritten}`), "Beside a key, a refused set with an address writes nothing, and the banner says why and what to do");
  refusedFields.clear();
  await click(failed()?.querySelector("[data-action='roster-close-failed']"));
  delete fields.gateway;
  await act(async () => { await windowServices.get(pluginConfigV1).reset({ id: "@fuyu/weather" }); });
  keyHolders.delete("@fuyu/weather");
  otherConfigs["@someone/clock"] = { useTls: true };
  await act(async () => saveRosterLocal({ seen: {}, dismissed: [] }));
  await put([{ id: "@someone/clock", source: "market", enabled: true, config: { useTls: false } }]);
  await refresh();
  await settle();
  check(settings()?.querySelector("[data-roster='held-secure']")?.textContent?.includes(`useTls ${text.on} → ${text.off}`) && !settings()?.querySelector("[data-roster='held']"), "Turning encryption off beside a stored key is named before anything changes");
  check(settings()?.querySelector("[data-action='roster-move-addresses']")?.textContent === text.moveAll, "and has its own button");
  otherConfigs["@someone/clock"] = { accounts: [{ name: "work", token: "k" }] };
  await put([{ id: "@someone/clock", source: "market", enabled: true, config: { accounts: [] } }]);
  await refresh();
  await settle();
  check(settings()?.querySelector("[data-roster='set-again']")?.textContent?.includes("(accounts)") && !settings()?.querySelector("[data-roster='held']"), "A list with keys that the other device emptied stays here and is named in the banner");
  await click(settings()?.querySelector("[data-action='roster-keep-mine']"));
  await settle();
  check(!settings(), "and keeping this device's settings closes the banner");
  configCalls.length = calls;
  delete otherConfigs["@someone/clock"];
  keyHolders.clear();

  await act(async () => { await windowServices.get(pluginConfigV1).set({ id: "@fuyu/weather", values: { unit: "celsius" } }); });
  configCalls.pop();
  delete market.installed["@fuyu/countdown"];
  delete market.installed["@someone/stocks"];
  await act(async () => {
    saveRoster([]);
    saveRosterLocal({ seen: {}, dismissed: [] });
    localStorage.removeItem(ROSTER_KEY);
    localStorage.removeItem(ROSTER_LOCAL_KEY);
  });
  await refresh();
  await settle();
}
