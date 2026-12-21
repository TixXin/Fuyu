import { HostCallError } from "../client/connection.mjs";
import { createBridge } from "../client/bridge.mjs";
import { createLoader } from "../client/loader.mjs";
import { createSlots, slotWindow } from "../client/slots.mjs";
import { createWindowServices } from "../client/window-services.mjs";
import { createLocaleStore } from "../locale.mjs";
import { SLOTS } from "../protocol.mjs";
import { isServiceDefinition } from "../services.mjs";
import { installDom, loadReactDomClient } from "./dom.mjs";

const DEFAULT_SLOT = "island.page/v1";
const DEFAULT_PLUGIN = "test-plugin";
const QUIET_ROUNDS = 3;
const MAX_ROUNDS = 200;
const tick = () => new Promise((done) => setTimeout(done, 0));

function asJson(value) {
  if (value === undefined) return undefined;
  try {
    return JSON.parse(JSON.stringify(value));
  } catch {
    return value;
  }
}

function answerFrom(table, method, params) {
  if (!table || !Object.hasOwn(table, method)) {
    return Promise.reject(new HostCallError("no-method", `ctx.host.call("${method}") has no answer in this test; pass renderSlot(..., { calls: { "${method}": … } }) or a test host`));
  }
  const value = table[method];
  return Promise.resolve().then(() => (typeof value === "function" ? value(params) : value)).then(asJson);
}

function fakeImpl(definition, impl) {
  if (!isServiceDefinition(definition)) throw new TypeError("a fake service needs the definition defineService() returned");
  const own = impl ?? {};
  const methods = {};
  for (const method of Object.keys(definition.methods)) {
    methods[method] = (params) => {
      const run = own[method];
      if (typeof run !== "function") return Promise.reject(new HostCallError("not-faked", `${definition.name} ${method} has no fake in this test; give it one in renderSlot(..., { services: [[${definition.name}, { ${method}() {} }]] })`));
      return Promise.resolve().then(() => run.call(own, params));
    };
  }
  return methods;
}

function hostServices(host) {
  if (!host) return null;
  return { get: (definition) => host.ctx.services.get(definition), list: () => [] };
}

function pickItem(registry, slot, id, plugin) {
  const items = registry.items(slot).filter((item) => item.owner === plugin);
  const item = id === undefined ? items[0] : items.find((entry) => entry.id === id);
  if (item) return item;
  const seen = registry.names().flatMap((name) => registry.items(name).filter((entry) => entry.owner === plugin).map((entry) => `${name} ${entry.id}`));
  throw new Error(`the plugin registered nothing in ${slot}${id === undefined ? "" : ` with the id "${id}"`}; it registered ${seen.length ? seen.join(", ") : "nothing"}`);
}

function targetOf(container, target) {
  const element = typeof target === "string" ? container.querySelector(target) : target;
  if (!element) throw new Error(`nothing in the rendered slot matches ${String(target)}`);
  return element;
}

export async function renderSlot(plugin, options = {}) {
  const { window: dom, document } = await installDom();
  const React = await import("react");
  const { createRoot } = await loadReactDomClient();
  const slot = options.slot ?? DEFAULT_SLOT;
  const customRule = options.slotRule && typeof options.slotRule === "object" ? options.slotRule : null;
  if (!Object.hasOwn(SLOTS, slot) && !customRule) throw new Error(`there is no slot ${slot}`);
  const window = options.window ?? customRule?.surface ?? slotWindow(slot);
  const host = options.host ?? null;
  const id = host ? host.id : (options.plugin ?? DEFAULT_PLUGIN);
  const calls = [];
  const bridge = createBridge((_method, { method, params }) => {
    calls.push({ method, params: asJson(params) });
    return host ? host.call(method, params, { window }) : answerFrom(options.calls, method, params);
  });
  const offHost = host ? host.ctx.clients.onMessage((message) => message.plugin === id && bridge.deliver({ plugin: id, topic: message.topic, data: asJson(message.data) })) : null;
  const services = createWindowServices({ remote: hostServices(host) });
  const fakes = new Map((options.services ?? []).map(([definition, impl]) => [definition?.name, services.provide(definition, fakeImpl(definition, impl), { owner: "test" })]));
  const registry = createSlots(customRule ? { ...SLOTS, [slot]: customRule } : SLOTS);
  const locale = createLocaleStore(options.locale ?? "zh-CN");
  const notes = [];
  const loader = createLoader({
    registry,
    base: "fuyu-test://plugin",
    locale,
    checkFile: async () => {},
    importModule: async () => ({ default: plugin }),
    connectPlugin: () => ({ bridge, services: { ...services, has: (name) => services.list().some((entry) => entry.name === name) }, ready: Promise.resolve(true) }),
    openSettings: async () => void notes.push({ kind: "settings.open" }),
    island: {
      open: async (_plugin, page) => void notes.push({ kind: "island.open", page: page ?? null }),
      openBuiltin: async (_plugin, target) => void notes.push({ kind: "island.openBuiltin", page: target }),
      collapse: async () => (notes.push({ kind: "island.collapse" }), true),
    },
  });
  await loader.sync([{ id: `${id}#${window}`, plugin: id, window, path: `${window}.js`, version: "test" }]);
  const state = loader.status().get(`${id}#${window}`);
  if (state?.state === "failed") {
    await loader.stop();
    offHost?.();
    throw new Error(`the plugin's ${window} code failed to load: ${state.error}`);
  }
  const item = pickItem(registry, slot, options.id, id);
  const container = document.createElement("div");
  container.className = "plugin-slot";
  container.dataset.slot = slot;
  document.body.append(container);
  const root = createRoot(container);
  const props = slot === "plugin-window.view/v1" ? { windowId: item.windowId ?? item.id, title: item.title ?? "", ...options.props } : { ...options.props };

  const idle = async () => {
    let last = container.innerHTML;
    let quiet = 0;
    for (let round = 0; round < MAX_ROUNDS && quiet < QUIET_ROUNDS; round += 1) {
      if (host) await host.idle();
      await tick();
      const now = container.innerHTML;
      quiet = now === last ? quiet + 1 : 0;
      last = now;
    }
  };
  const fire = async (target, event) => {
    targetOf(container, target).dispatchEvent(event);
    await idle();
  };

  root.render(React.createElement(item.component, props));
  await idle();
  let unmounted = false;
  const rendered = {
    container,
    document,
    window: dom,
    item,
    calls,
    notes,
    html: () => container.innerHTML,
    text: () => container.textContent ?? "",
    find: (selector) => container.querySelector(selector),
    findAll: (selector) => [...container.querySelectorAll(selector)],
    getByText(text) {
      const match = (node) => (typeof text === "string" ? node.textContent?.trim() === text : text.test(node.textContent ?? ""));
      const found = [...container.querySelectorAll("*")].filter((node) => match(node) && ![...node.children].some(match));
      if (found.length === 0) throw new Error(`no element in the rendered slot has the text ${String(text)}; it shows: ${container.textContent}`);
      return found[0];
    },
    idle,
    click: (target) => fire(target, new dom.MouseEvent("click", { bubbles: true, cancelable: true, button: 0 })),
    async input(target, value) {
      const element = targetOf(container, target);
      const proto = element instanceof dom.HTMLTextAreaElement ? dom.HTMLTextAreaElement.prototype : element instanceof dom.HTMLSelectElement ? dom.HTMLSelectElement.prototype : dom.HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(element, value);
      element.dispatchEvent(new dom.Event("input", { bubbles: true }));
      element.dispatchEvent(new dom.Event("change", { bubbles: true }));
      await idle();
    },
    press: (target, key, init = {}) => fire(target, new dom.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init })),
    async emit(topic, data) {
      bridge.deliver({ plugin: id, topic, data: asJson(data) });
      await idle();
    },
    async setLocale(next) {
      locale.set(next);
      await idle();
    },
    async rerender(nextProps = {}) {
      root.render(React.createElement(item.component, { ...props, ...nextProps }));
      await idle();
    },
    async serviceEvent(definition, event, data) {
      const fake = fakes.get(typeof definition === "string" ? definition : definition?.name);
      if (!fake) throw new Error(`${String(definition?.name ?? definition)} has no fake in this render; pass it in renderSlot(..., { services })`);
      fake.emit(event, asJson(data));
      await idle();
    },
    async unmount() {
      if (unmounted) return;
      unmounted = true;
      root.unmount();
      container.remove();
      offHost?.();
      await Promise.all([...fakes.values()].map((fake) => fake.dispose()));
      await loader.stop();
    },
  };
  if (Symbol.asyncDispose) rendered[Symbol.asyncDispose] = () => rendered.unmount();
  return rendered;
}
