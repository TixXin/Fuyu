import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { pluginConfigV1, type PluginConfigEntry, type PluginConfigValues } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import "../../../src/desktop/ui/windows/settings/PluginPage.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");

const { windowServices } = await import("../../../src/desktop/ui/features/plugin-kernel/services");
const { PluginSchemaForm } = await import("../../../src/desktop/ui/windows/settings/PluginSchemaForm");

const ID = "@someone/feeds";
const loc = (zh: string, en: string) => ({ "zh-CN": zh, en });
const SCHEMA = {
  type: "object",
  properties: {
    mode: { type: "string", title: loc("来源", "Source"), enum: ["simple", "custom"], enumTitles: { simple: loc("内置", "Built-in"), custom: loc("自定义", "Custom") }, default: "simple" },
    endpoint: { type: "string", title: loc("自定义地址", "Custom address"), when: { mode: "custom" } },
    days: { type: "array", title: loc("刷新的日子", "Refresh days"), items: { type: "string", enum: ["mon", "tue", "wed"], enumTitles: { mon: loc("周一", "Mon"), tue: loc("周二", "Tue"), wed: loc("周三", "Wed") } }, default: ["mon"] },
    tags: { type: "array", title: loc("关键词", "Keywords"), items: { type: "string" }, minItems: 1, maxItems: 3, default: ["fuyu"] },
    feeds: { type: "array", title: loc("订阅源", "Feeds"), items: { type: "object", properties: { url: { type: "string", title: loc("地址", "Address") }, every: { type: "integer", title: loc("间隔（分钟）", "Every (min)"), minimum: 1, default: 30 } } }, default: [{ url: "https://example.com/a-very-long-feed-address/that/keeps/going/rss.xml", every: 15 }] },
    proxy: { type: "object", title: loc("代理", "Proxy"), properties: { host: { type: "string", title: loc("主机", "Host") }, port: { type: "integer", title: loc("端口", "Port"), default: 8080 } }, default: { host: "127.0.0.1", port: 8080 } },
    token: { type: "string", format: "secret", title: loc("访问令牌", "Access token") },
    folder: { type: "string", format: "folder", title: loc("下载到", "Save to") },
    note: { type: "string", format: "multiline", title: loc("备注", "Notes") },
  },
};
const defaults: PluginConfigValues = { mode: "simple", days: ["mon"], tags: ["fuyu"], feeds: SCHEMA.properties.feeds.default, proxy: SCHEMA.properties.proxy.default };
let overrides: PluginConfigValues = {};
let ignoredKeys: string[] = [];
let tokenSaved = true;
const secretCalls: Array<string | null> = [];
const sets: PluginConfigValues[] = [];
const last = () => sets[sets.length - 1];
const entryOf = (): PluginConfigEntry => ({
  id: ID,
  schema: SCHEMA,
  values: { ...defaults, ...overrides },
  defaults,
  secrets: { token: tokenSaved },
  ...(ignoredKeys.length > 0 ? { ignoredKeys: [...ignoredKeys] } : {}),
}) as unknown as PluginConfigEntry;

windowServices.provide(pluginConfigV1, {
  list: () => ({ items: [entryOf()] }),
  get: () => entryOf(),
  set: ({ values }) => {
    sets.push(values);
    overrides = { ...overrides, ...values };
    return entryOf();
  },
  reset: () => {
    overrides = {};
    ignoredKeys = [];
    return entryOf();
  },
  setSecret: ({ key, value }) => {
    secretCalls.push(key === "token" ? value : `wrong key ${key}`);
    tokenSaved = value !== null && value !== "";
    return entryOf();
  },
  readRaw: ({ id }) => ({ id, raw: { ...overrides }, ignoredKeys: [...ignoredKeys] }),
});

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const settle = (ms = 60) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const row = (key: string) => stage.querySelector<HTMLElement>(`[data-schema-field='${key}']`);
const until = async (condition: () => unknown, label: string) => {
  for (let tries = 0; tries < 40 && !condition(); tries += 1) await settle(50);
  check(condition(), label);
};
const setSelect = async (select: HTMLSelectElement, value: string) => {
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")!.set!.call(select, value);
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
};
const click = (element: HTMLElement | null | undefined) => act(async () => { element?.click(); });

try {
  await act(async () => {
    createRoot(stage).render(<StrictMode><I18nProvider><PluginSchemaForm pluginId={ID} /></I18nProvider></StrictMode>);
  });
  await until(() => row("mode"), "The form loads the plugin's schema");

  check(row("days")?.querySelectorAll("input[type='checkbox']").length === 3 && row("days")?.textContent?.includes("周一"), "A list of enum items shows one checkbox per option with its localized title");
  check(row("tags")?.querySelectorAll("[data-schema-item]").length === 1 && row("tags")?.querySelector<HTMLButtonElement>(".plugin-schema__remove")?.disabled, "A plain list shows its items, and the last item cannot be removed below minItems");
  check(row("feeds")?.querySelectorAll(".plugin-schema__item--object input").length === 2, "A list of objects shows each item as a small card of its own fields");
  check(row("proxy")?.querySelectorAll("input").length === 2, "An object shows its fields side by side");
  check(row("token")?.querySelector("input[type='password']") && row("token")?.textContent?.includes("已保存"), "A secret field shows a password input and says it is saved, without the value");
  check(row("folder")?.querySelector("button") && row("note")?.querySelector("textarea"), "A folder field has a choose button and a multiline field a textarea");
  check(!row("endpoint"), "A field with when stays hidden until its condition holds");

  await setSelect(row("mode")!.querySelector("select")!, "custom");
  await until(() => row("endpoint"), "Choosing the custom source shows the custom address field");
  check(JSON.stringify(last()) === JSON.stringify({ mode: "custom" }), "and the choice is saved through plugin-config/v1");

  await click(row("days")!.querySelectorAll<HTMLInputElement>("input[type='checkbox']")[2]);
  await until(() => JSON.stringify(last()) === JSON.stringify({ days: ["mon", "wed"] }), "Ticking another day saves the days in the schema's order");

  await click(row("tags")!.querySelector<HTMLButtonElement>(".plugin-schema__add"));
  await until(() => row("tags")?.querySelectorAll("[data-schema-item]").length === 2, "Adding a keyword appends a blank item");
  check(JSON.stringify(last()) === JSON.stringify({ tags: ["fuyu", ""] }) && !row("tags")!.querySelector<HTMLButtonElement>(".plugin-schema__remove")!.disabled, "and items can be removed again once above minItems");
  await click([...row("token")!.querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent === "清除"));
  await until(() => row("token")?.textContent?.includes("未设置"), "Clearing the secret asks the credential store to remove it, and the row says it is not set");
  const secretInput = row("token")!.querySelector<HTMLInputElement>("input[type='password']")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(secretInput, "s3cret");
    secretInput.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await click([...row("token")!.querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent === "保存"));
  await until(() => row("token")?.textContent?.includes("已保存") && secretInput.value === "", "Saving a new secret sends it to setSecret, empties the input and shows it as saved");
  check(JSON.stringify(secretCalls) === JSON.stringify([null, "s3cret"]), "and the secret goes only through setSecret");
  check(Object.values(sets).every((values) => !("token" in values)), "No save ever writes the secret into config values");

  stage.style.width = "320px";
  await settle();
  const overflowing = [...stage.querySelectorAll<HTMLElement>(".plugin-panel__schema-row")].filter((element) => element.scrollWidth > element.clientWidth + 1).map((element) => element.dataset.schemaField);
  check(overflowing.length === 0, `In a narrow settings window no row overflows sideways (overflowing: ${overflowing.join(", ") || "none"})`);
  const path = row("feeds")!.querySelector<HTMLElement>(".plugin-schema__item--object input");
  check(path && path.getBoundingClientRect().right <= row("feeds")!.getBoundingClientRect().right + 0.5, "and a long feed address stays inside its card");

  const savedOverrides = { ...overrides };
  const probe = document.createElement("div");
  document.body.appendChild(probe);
  const probeRoot = createRoot(probe);
  ignoredKeys = ["legacyCity"];
  await act(async () => {
    probeRoot.render(<StrictMode><I18nProvider><PluginSchemaForm pluginId={ID} /></I18nProvider></StrictMode>);
  });
  await until(() => probe.querySelector("[data-schema-ignored='legacyCity']")?.textContent?.includes("legacyCity"), "Ignored legacy config keys render a notice banner");
  await click(probe.querySelector<HTMLButtonElement>("[data-action='reset-plugin-config']"));
  await until(() => !probe.querySelector("[data-schema-ignored]"), "Resetting clears the ignored config keys notice banner");
  await act(async () => { probeRoot.unmount(); });
  probe.remove();
  overrides = savedOverrides;

  results.dataset.result = "passed";
  results.textContent = [...messages, `ALL PASS (${messages.length})`].join("\n");
} catch (error) {
  results.dataset.result = "failed";
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
}
