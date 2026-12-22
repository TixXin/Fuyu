import { act } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import "../../../src/desktop/ui/windows/settings/PluginPage.css";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { FuyuProfile } from "../../../src/desktop/ui/lib/profile/plan";
import { configCalls, keyHolders, locale, otherConfigs } from "../plugin/pluginPageMocks";

const { ProfileApplyModal } = await import("../../../src/desktop/ui/windows/settings/profile/ProfileApplyModal");

const text = TRANSLATIONS[locale].settings.backup.profile;
const results = document.querySelector<HTMLElement>("#results")!;
const stage = document.querySelector<HTMLElement>("#stage")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 80) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector);

const profile: FuyuProfile = {
  format: "fuyu-profile",
  version: 1,
  exportedAt: "2026-12-11T08:00:00Z",
  from: { app: "0.4.0", platform: "windows" },
  plugins: [{ id: "@someone/clock", source: "market", enabled: true, config: { server: "https://theirs.example", face: "round" }, configLocal: ["cliPath"] }],
  builtins: {},
  settings: {},
  machineSpecific: ["plugins.@someone/clock.cliPath"],
};

async function open(exportedAt: string, config = profile.plugins[0].config) {
  const root = createRoot(stage);
  const shown = { source: "file", label: "work.fuyu-profile", profile: { ...profile, exportedAt, plugins: [{ ...profile.plugins[0], config }] } } as Parameters<typeof ProfileApplyModal>[0]["pending"];
  await act(async () => root.render(<I18nProvider><ProfileApplyModal pending={shown} onClose={() => undefined} onOpenMarket={() => undefined} /></I18nProvider>));
  await settle();
  return root;
}

const apply = async () => {
  await act(async () => find("[data-profile-confirm]")!.click());
  await settle(200);
};

try {
  otherConfigs["@someone/clock"] = { server: "https://mine.example" };
  keyHolders.add("@someone/clock");

  let root = await open("a");
  check(find("[data-profile-address='@someone/clock']")?.textContent?.includes("https://mine.example → https://theirs.example"), "The dialog shows the server a plugin would switch to next to the one here");
  check(find("[data-profile-set-again]")?.textContent?.includes(text.setAgain) && find("[data-profile-set-again]")?.textContent?.includes("cliPath"), "It names what has to be set again on this computer");
  check(find<HTMLInputElement>("[data-profile-move='@someone/clock']")?.checked === false, "With a stored key, switching the address is off until ticked");
  await apply();
  check(configCalls.join() === 'set:@someone/clock:{"face":"round"}', "Applying changes the rest and keeps this computer's address");
  check(find("[data-profile-kept]"), "and the result says the address was kept");
  await act(async () => root.unmount());

  configCalls.length = 0;
  root = await open("b");
  await act(async () => find("[data-profile-move='@someone/clock']")!.click());
  await apply();
  check(configCalls.join() === 'set:@someone/clock:{"server":"https://theirs.example","face":"round"}' && !find("[data-profile-kept]"), "After ticking, the address from the profile is used");
  await act(async () => root.unmount());

  configCalls.length = 0;
  otherConfigs["@someone/clock"] = { server: "https://theirs.example", face: "round", useTls: true };
  root = await open("d", { server: "https://theirs.example", face: "square", useTls: false });
  check(find("[data-profile-address='@someone/clock'][data-held='true']")?.textContent?.includes(`${text.on} → ${text.off}`) && find("[data-profile-move='@someone/clock']")?.parentElement?.textContent === text.moveSecure(find("[data-profile-address] .profile-apply__name")!.textContent!.split(" · ")[0]), "With a stored key, turning encryption off is listed and needs a tick");
  await apply();
  check(configCalls.join() === 'set:@someone/clock:{"face":"square"}', "and is left out until then");
  await act(async () => root.unmount());
  otherConfigs["@someone/clock"] = { server: "https://theirs.example", face: "round" };

  configCalls.length = 0;
  keyHolders.clear();
  root = await open("c");
  check(find("[data-profile-addresses]") && !find("[data-profile-move]"), "Without a stored key the address is listed and needs no tick");
  const dialog = find("[data-profile-apply]")!;
  check(dialog.scrollWidth <= dialog.clientWidth + 1, "Nothing spills out sideways");

  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
