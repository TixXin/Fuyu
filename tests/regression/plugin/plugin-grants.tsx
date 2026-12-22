import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { HOST, PLUGIN, REASON, ipc, locale, market } from "./pluginPageMocks";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { PluginStatus } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";

const { PluginsView } = await import("../../../src/desktop/ui/windows/settings/PluginsSettingsPage");

const text = TRANSLATIONS[locale].settings.pluginHost;
const copy = text.grantPrompt;
const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 60) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const until = async <T,>(read: () => T | null | undefined | false, label: string): Promise<T> => {
  for (let i = 0; i < 60; i += 1) {
    const value = read();
    if (value) return value;
    await settle(50);
  }
  throw new Error(`timed out waiting for ${label}`);
};
const click = (element: Element | null | undefined) => act(async () => { if (!element) throw new Error("missing element to click"); (element as HTMLElement).click(); });

async function show(plugins: PluginStatus[]) {
  const host = document.createElement("div");
  stage.replaceChildren(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(
      <StrictMode>
        <I18nProvider>
          <PluginsView view={{ connection: "open", plugins, host: HOST, memory: null, safeMode: null }} node={null} builtins={ipc.builtins} onOpenPage={() => undefined} />
        </I18nProvider>
      </StrictMode>,
    );
  });
  await settle(120);
  return () => act(async () => root.unmount());
}

const WEATHER: PluginStatus = { ...PLUGIN.weather, permissions: ["system:audio", "windows:write"] };
const CLOCK: PluginStatus = { ...PLUGIN.clock, permissions: ["system:power", "approvals:decide"] };
const SKETCHY: PluginStatus = { ...PLUGIN.sketchy, permissions: ["system:display"] };
const FAILED: PluginStatus = { ...CLOCK, state: "failed", error: "not granted" };
const OFF: PluginStatus = { ...PLUGIN.gadget, permissions: ["system:apps"] };
const APPROVALS_ONLY: PluginStatus = { ...PLUGIN.translator, permissions: ["approvals:decide"] };
const RESTRICTED: PluginStatus = { ...PLUGIN.linked, unreachableClients: [], permissions: ["system:apps"], tier: "restricted", heldClients: ["island"] };
const PHONE_PERMISSIONS = ["approvals:read", "approvals:decide", "system:read", "system:power", "system:audio", "system:display", "computer:read", "computer:control", "agents:transcript"];
const PHONE: PluginStatus = { id: "@fuyu/mobile-bridge", name: "Phone remote", state: "running", kind: "third-party", source: "market", permissions: PHONE_PERMISSIONS };
const IMPOSTOR: PluginStatus = { ...PHONE, id: "@someone/phone", name: "Impostor phone", permissions: PHONE_PERMISSIONS };
Object.assign(market.installed, { "@someone/sketchy": "0.5.0", "@someone/translator": "1.0.0" });

const grants = () => ipc.calls.filter((call) => call.startsWith("grant:"));
const banner = () => stage.querySelector<HTMLElement>("[data-banner='grants']");
const dialog = () => document.querySelector<HTMLElement>("[data-grant-all]");
const prompt = () => document.querySelector<HTMLElement>("[data-grant-prompt]");
const confirm = () => dialog()?.querySelector<HTMLButtonElement>("[data-action='grant-all-confirm']") ?? null;

try {
  let close = await show([WEATHER, OFF, APPROVALS_ONLY, RESTRICTED]);
  const allow = await until(() => stage.querySelector("[data-plugin='@fuyu/weather'] [data-row-action='grant']"), "the row to ask");
  check(!banner(), "With only one plugin that can be allowed here there is no banner; switched-off, restricted and approvals-only plugins do not count");
  check(allow.textContent === text.page.actions.grant(2) && text.page.actions.grant(1) !== text.page.actions.grant(2), "A plugin waiting on several abilities offers to allow them all at once");
  const heldRow = stage.querySelector("[data-plugin='@me/linked'] [data-note='interfaceHeld']");
  check(heldRow?.textContent?.includes(text.page.notes.interfaceHeld) && heldRow.querySelector("[data-row-action='trust']"), "A restricted plugin's row says its interface loads once it is trusted, and leads to where that is done");
  await click(allow);
  check(prompt()?.querySelectorAll("[data-grant-need]").length === 2 && prompt()?.querySelector("[data-action='grant-allow']")?.textContent === copy.allowAll && grants().length === 0, "It lists the abilities first and allows nothing yet");
  await click(prompt()?.querySelector("[data-action='grant-allow']"));
  await until(() => !prompt(), "the prompt to close");
  check(grants().join() === "grant:@fuyu/weather:audio=true,grant:@fuyu/weather:windows-write=true", "One click allows every listed ability");
  await close();

  ipc.calls.length = 0;
  close = await show([WEATHER, CLOCK, SKETCHY, OFF, APPROVALS_ONLY, RESTRICTED]);
  await until(banner, "the banner");
  check(banner()?.textContent?.includes(copy.bulk.banner(3)), "With several plugins waiting, a banner counts the ones that can be allowed at once");
  await click(banner()?.querySelector("[data-action='grant-all']"));
  check([...dialog()!.querySelectorAll<HTMLElement>("[data-grant-plugin]")].map((item) => item.dataset.grantPlugin).sort().join() === "@fuyu/weather,@someone/clock,@someone/sketchy", "The dialog lists exactly those plugins");
  check(dialog()?.querySelector("[data-grant-plugin='@someone/clock'] [data-grant-need='approvals']")?.textContent?.includes(copy.inDetails) && dialog()?.textContent?.includes(text.systemGrant.riskWarning) && grants().length === 0, "with every ability and the risk spelled out, agent approvals left to the details, and nothing allowed yet");
  check(confirm()?.textContent === copy.bulk.confirm(3), "Everything is ticked, and the button says how many plugins it will allow");
  for (const input of dialog()!.querySelectorAll<HTMLInputElement>("[data-grant-plugin] input")) await click(input);
  check(confirm()?.disabled === true, "With nothing ticked there is nothing to confirm");
  await click(dialog()?.querySelector("[data-grant-plugin='@fuyu/weather'] input"));
  await click(dialog()?.querySelector("[data-grant-plugin='@someone/clock'] input"));
  ipc.refuseGrantFor = "@fuyu/weather";
  await click(confirm());
  await until(() => dialog()?.querySelector("[data-grant-plugin='@fuyu/weather'] [role='alert']"), "the failure");
  check(grants().includes("grant:@someone/clock:power=true") && !grants().some((call) => call.includes("sketchy")), "One plugin failing does not stop the others, and an unticked plugin is left alone");
  check(!dialog()?.querySelector("[data-grant-plugin='@someone/clock']") && dialog()?.querySelector("[data-grant-plugin='@someone/sketchy']"), "Afterwards only the failed and the unticked plugins are still listed");
  ipc.refuseGrantFor = null;
  await click(confirm());
  await until(() => !dialog(), "the dialog to close");
  check(grants().includes("grant:@fuyu/weather:windows-write=true"), "Trying again allows it and closes the dialog");
  await close();

  ipc.calls.length = 0;
  market.revocationCases = true;
  close = await show([WEATHER, CLOCK, SKETCHY]);
  const warnedRow = await until(() => stage.querySelector<HTMLElement>("[data-plugin='@someone/sketchy'] [data-note='warned']"), "the market warning on the row");
  check(warnedRow.textContent?.includes(REASON.sketchy[locale]) && stage.querySelector("[data-plugin='@someone/sketchy'] [data-row-action='grant']"), "A plugin the market warned about still shows the warning while it waits to be allowed");
  await click((await until(banner, "the banner")).querySelector("[data-action='grant-all']"));
  const warnedItem = dialog()!.querySelector<HTMLElement>("[data-grant-plugin='@someone/sketchy']")!;
  check(warnedItem.querySelector("[data-grant-market-warning]")?.textContent?.includes(REASON.sketchy[locale]) && warnedItem.querySelector("input")?.checked === false && confirm()?.textContent === copy.bulk.confirm(2), "In the dialog it carries the warning and is left unticked");
  await click(confirm());
  await until(() => !dialog()?.querySelector("[data-grant-plugin='@fuyu/weather']"), "the others to be allowed");
  check(!grants().some((call) => call.includes("sketchy")), "so allowing everything does not allow it");
  await close();
  market.revocationCases = false;

  ipc.calls.length = 0;
  close = await show([PHONE, IMPOSTOR]);
  const items = text.grantPrompt.phone.items;
  await click(await until(() => stage.querySelector("[data-plugin='@someone/phone'] [data-row-action='grant']"), "the impostor row"));
  check(!prompt()?.querySelector("input[type='checkbox']") && prompt()?.querySelector("[data-grant-need='approvals']")?.textContent?.includes(copy.inDetails), "Another plugin asking for the same abilities gets the ordinary prompt, with approvals left to the details");
  await click(prompt()?.querySelector("[data-action='grant-later']"));
  await click(await until(() => stage.querySelector("[data-plugin='@fuyu/mobile-bridge'] [data-row-action='grant']"), "the phone remote row"));
  const keys = [...prompt()!.querySelectorAll<HTMLElement>("[data-grant-need]")].map((item) => item.dataset.grantNeed);
  check(keys.join() === "system:audio,system:display,system:power,system:computer,approvals", "The phone remote's prompt lists every ability it needs, agent approvals and desktop control included");
  const boxes = () => [...prompt()!.querySelectorAll<HTMLInputElement>("[data-grant-need] input[type='checkbox']")];
  check(boxes().length === 5 && boxes().every((box) => box.checked) && grants().length === 0, "Each one has its own checkbox, all ticked, and nothing is allowed yet");
  const body = prompt()!.textContent ?? "";
  check([items.approvals, items.computer, items.power, items.audio, items.display].every((item) => body.includes(item.title) && body.includes(item.description)) && prompt()?.querySelector("[data-phone-warning]") && prompt()?.querySelector("[data-action='grant-allow']")?.textContent === copy.phone.allow(5), "In plain words, with the consequences spelled out and the button counting what it will allow");
  await click(prompt()?.querySelector("[data-grant-need='system:power'] input"));
  await click(prompt()?.querySelector("[data-grant-need='system:audio'] input"));
  check(prompt()?.querySelector("[data-action='grant-allow']")?.textContent === copy.phone.allow(3), "Unticking an item takes it off the count");
  await click(prompt()?.querySelector("[data-action='grant-allow']"));
  await until(() => !prompt(), "the phone prompt to close");
  check(grants().sort().join() === "grant:@fuyu/mobile-bridge:computer=true,grant:@fuyu/mobile-bridge:display=true" && ipc.calls.includes("approval:@fuyu/mobile-bridge=allow-session-and-deny") && !ipc.calls.some((call) => call.includes("power") || call.includes("audio")), "Allowing grants the ticked abilities and approvals at the highest level, and leaves the unticked ones alone");
  await close();

  ipc.calls.length = 0;
  ipc.approvalGrantsFail = true;
  close = await show([PHONE]);
  await click(await until(() => stage.querySelector("[data-plugin='@fuyu/mobile-bridge'] [data-row-action='grant']"), "the phone remote row"));
  check(!prompt()?.querySelector("[data-grant-need='approvals']") && prompt()?.querySelectorAll("[data-grant-need]").length === 4, "When the existing approval levels cannot be read, the approvals item is not offered, so a lower level cannot be raised by mistake");
  await click(prompt()?.querySelector("[data-action='grant-allow']"));
  await until(() => !prompt(), "the prompt to close");
  check(!ipc.calls.some((call) => call.startsWith("approval:")), "and allowing the rest writes no approval level");
  ipc.approvalGrantsFail = false;
  await close();

  ipc.calls.length = 0;
  market.calls.length = 0;
  close = await show([WEATHER, FAILED]);
  const first = await until(prompt, "the prompt for a plugin that could not start");
  await click(first.querySelector("[data-action='grant-later']"));
  await click((await until(banner, "the banner")).querySelector("[data-action='grant-all']"));
  await click(confirm());
  await until(() => !dialog(), "the dialog to close");
  check(market.calls.filter((call) => call.startsWith("enabled:")).join() === "enabled:@someone/clock=false,enabled:@someone/clock=true", "Only the plugin that had failed is restarted after it is allowed");

  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
