export const PAGE_SLOT = "island.page/v1";
export const BAR_SLOT = "island.collapsed/v1";
export const ALERT_SLOT = "island.alert/v1";
export const NOTICE_SLOT = "island.notice/v1";
export const SETTINGS_SLOT = "settings.section/v1";
export const WINDOW_SLOT = "plugin-window.view/v1";
export const WINDOW_SIZE = Object.freeze({ wide: Object.freeze({ width: 480, height: 320 }), narrow: Object.freeze({ width: 320, height: 240 }) });
export const PAGE_SIZE = Object.freeze({ width: 792, height: 360 });
export const BOARD_SIZES = Object.freeze({ wide: Object.freeze({ page: PAGE_SIZE.width, settings: 720 }), narrow: Object.freeze({ page: 480, settings: 532 }) });

export const CORE_JS = `
import { Component, createElement as h } from "react";
import { shot } from "fuyu-shots:prelude";

export const PAGE_SLOT = ${JSON.stringify(PAGE_SLOT)};
export const BAR_SLOT = ${JSON.stringify(BAR_SLOT)};
export const ALERT_SLOT = ${JSON.stringify(ALERT_SLOT)};
export const NOTICE_SLOT = ${JSON.stringify(NOTICE_SLOT)};
export const SETTINGS_SLOT = ${JSON.stringify(SETTINGS_SLOT)};
export const WINDOW_SLOT = ${JSON.stringify(WINDOW_SLOT)};
const SIZES = ${JSON.stringify(BOARD_SIZES)};
const WINDOW_SIZES = ${JSON.stringify(WINDOW_SIZE)};
const sizes = SIZES[shot.size] ?? SIZES.wide;
const isFunction = (value) => typeof value === "function";
const list = (value) => (Array.isArray(value) ? value : []);

export function localized(value) {
  if (typeof value === "string") return value;
  if (value && typeof value === "object") return value[shot.locale] ?? value.en ?? value["zh-CN"] ?? "";
  return "";
}

function remoteHost(base, onMessage) {
  const source = new EventSource(base + "/host/events");
  source.onmessage = (event) => {
    const message = JSON.parse(event.data);
    onMessage(message.topic, message.data);
  };
  return async (window, method, params) => {
    const response = await fetch(base + "/host/call", { method: "POST", headers: { "content-type": "text/plain" }, body: JSON.stringify({ window, method, params: params ?? null }) });
    const answer = await response.json();
    if (answer.error) throw Object.assign(new Error(answer.error.message), { code: answer.error.code });
    return answer.result;
  };
}

export function createWorld(data, { live = false, onMissing = () => {}, onNote = () => {}, host = null } = {}) {
  const registered = [];
  const hostListeners = new Set();
  const serviceListeners = new Set();
  const unanswered = new Set();
  const unansweredServices = new Set();
  const services = data.services && typeof data.services === "object" ? data.services : {};
  const demo = {
    publish(topic, payload) {
      for (const entry of [...hostListeners]) if (entry.topic === topic) entry.listener(payload);
    },
    serviceEvent(service, event, payload) {
      for (const entry of [...serviceListeners]) if (entry.service === service && entry.event === event) entry.listener(payload);
    },
    every(ms, run) {
      if (!live) return () => {};
      const id = setInterval(run, Math.max(50, Number(ms) || 1000));
      return () => clearInterval(id);
    },
  };
  const remote = host ? remoteHost(host, (topic, payload) => demo.publish(topic, payload)) : null;
  const answer = (table, key, missing, params) => {
    if (!table || typeof table !== "object" || !Object.hasOwn(table, key)) {
      missing();
      return Promise.reject(new Error("the sample has no answer for this call"));
    }
    const value = table[key];
    return new Promise((resolve) => resolve(isFunction(value) ? value(params, demo) : value));
  };
  const remover = (set, entry) => async () => {
    set.delete(entry);
  };
  const adder = (window) => (name, item) => {
    registered.push({ name, item, window });
    return async () => {};
  };
  const definer = () => (name, spec = {}) => {
    const allowlist = Array.isArray(spec?.props) ? spec.props : [];
    const pickProps = (raw) => {
      if (!raw || typeof raw !== "object") return {};
      if (allowlist.length === 0) return {};
      const out = {};
      for (const key of allowlist) {
        if (Object.hasOwn(raw, key) && raw[key] !== undefined) out[key] = raw[key];
      }
      return out;
    };
    const matching = () => registered.filter((entry) => entry.name === name);
    const listEntries = () => matching().map((entry, idx) => ({ id: entry.item.id ?? String(idx), plugin: shot.plugin || "preview", order: entry.item.order ?? 0, replaces: [], meta: {} }));
    const renderItems = (opts = {}) => {
      const filtered = pickProps(opts.props);
      return matching().map((entry, idx) =>
        h(Boundary, { key: (entry.item.id ?? idx) + ":" + idx, onError: opts.onError ?? (() => {}) }, h("div", { className: "plugin-slot", "data-slot": name }, isFunction(entry.item.component) ? h(entry.item.component, filtered) : null)),
      );
    };
    return {
      slot: name,
      owner: shot.plugin || "preview",
      active: true,
      list: listEntries,
      onChange: () => async () => {},
      render: renderItems,
      Slot: (props = {}) => renderItems(props),
      dispose: async () => {},
    };
  };
  const slotsFor = (window) => ({ add: adder(window), define: definer() });
  const hostFor = (window) => ({
    call(method, params) {
      if (remote) return remote(window, method, params);
      return answer(data.host?.calls, method, () => {
        unanswered.add(method);
        onMissing(method);
      }, params);
    },
    on(topic, listener) {
      const entry = { topic, listener };
      hostListeners.add(entry);
      return remover(hostListeners, entry);
    },
  });
  const ctx = {
    slots: slotsFor("island"),
    keys: { bind: () => async () => {}, reserved: [] },
    host: hostFor("island"),
    services: {
      get(definition) {
        const name = String(definition?.name ?? "");
        const client = {};
        for (const method of Object.keys(definition?.methods ?? {})) {
          client[method] = (params) => answer(services[name]?.calls, method, () => {
            unansweredServices.add(name + " " + method);
            onMissing(name + " " + method);
          }, params);
        }
        client.on = (event, listener) => {
          const entry = { service: name, event, listener };
          serviceListeners.add(entry);
          return remover(serviceListeners, entry);
        };
        return Object.freeze(client);
      },
      has: (name) => Object.hasOwn(services, name),
      list: () => Object.keys(services).map((name) => ({ name })),
    },
    locale: { current: shot.locale, onChange: () => async () => {}, pick: (map) => localized(map) },
    effect(run) {
      const dispose = run();
      return async () => {
        if (isFunction(dispose)) dispose();
      };
    },
    settings: { open: async () => onNote("settings") },
    island: {
      open: async () => onNote("open"),
      collapse: async () => {
        onNote("collapse");
        return false;
      },
    },
  };
  const deliver = () => {
    if (!remote) for (const event of list(data.host?.events)) demo.publish(event.topic, event.data);
    for (const [service, entry] of Object.entries(services)) for (const event of list(entry?.events)) demo.serviceEvent(service, event.event, event.data);
  };
  const windowCtx = (window) => (window === "island" ? ctx : { ...ctx, slots: slotsFor(window), host: hostFor(window) });
  return { ctx, windowCtx, registered, demo, deliver, unanswered, unansweredServices };
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

export async function settle(root) {
  const started = performance.now();
  let last = root.innerHTML;
  let since = started;
  for (;;) {
    await sleep(50);
    const now = performance.now();
    const html = root.innerHTML;
    if (html !== last) {
      last = html;
      since = now;
    } else if (now - since >= 300) return true;
    if (now - started > 8000) return false;
  }
}

export function applyOf(plugin) {
  const apply = typeof plugin === "function" ? plugin : plugin?.apply;
  return typeof apply === "function" ? (ctx) => apply.call(plugin, ctx) : null;
}

export class Boundary extends Component {
  constructor(props) {
    super(props);
    this.state = { failed: false };
  }
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(error) {
    this.props.onError(error);
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

export function Page({ item }) {
  const title = localized(item.title);
  const icon = item.icon ? h(Boundary, { onError: () => {} }, h(item.icon, { size: 15, strokeWidth: 1.8 })) : title.slice(0, 1);
  const style = { width: shot.width ?? sizes.page, height: shot.height ?? ${PAGE_SIZE.height} };
  return h(
    "section",
    { className: "fuyu-shot fuyu-shot--page", style },
    h("header", { className: "fuyu-shot__header" }, h("span", { className: "fuyu-shot__dot", title }, icon)),
    h("div", { className: "fuyu-shot__content" }, h("div", { className: "plugin-slot", "data-slot": PAGE_SLOT }, h(item.component))),
  );
}

export function Bar({ item }) {
  return h(
    "section",
    { className: "fuyu-shot fuyu-shot--bar" },
    h("span", { className: "fuyu-shot__fit" }, h("div", { className: "plugin-slot", "data-slot": BAR_SLOT }, h(item.component))),
  );
}

const slotOf = (slot, component) => (isFunction(component) ? h("div", { className: "plugin-slot", "data-slot": slot }, h(component)) : null);

function Strip({ wings = false, children }) {
  return h("section", { className: "fuyu-shot fuyu-shot--bar fuyu-shot--strip" + (wings ? " fuyu-shot--wings" : "") }, children);
}

export function Alert({ item }) {
  return h(
    "div",
    { className: "fuyu-shot-pair" },
    h(Strip, null, slotOf(ALERT_SLOT, item.popup ?? item.component)),
    h(Strip, { wings: true }, h("span", { className: "fuyu-shot__fit" }, slotOf(ALERT_SLOT, item.component)), h("span", { className: "fuyu-shot__notch" }), h("span", { className: "fuyu-shot__fit" }, slotOf(ALERT_SLOT, item.trailing))),
  );
}

export function Notice({ item }) {
  return h(Strip, null, h("span", { className: "fuyu-shot__fit" }, slotOf(NOTICE_SLOT, item.component)), slotOf(NOTICE_SLOT, item.actions));
}

export function PluginWindow({ item }) {
  const title = localized(item.title) || item.windowId || item.id;
  const size = WINDOW_SIZES[shot.size] ?? WINDOW_SIZES.wide;
  return h(
    "section",
    { className: "fuyu-shot fuyu-shot--window", style: { width: size.width } },
    h("header", { className: "fuyu-shot__titlebar" }, h("span", null, title + " · " + (shot.plugin || "plugin")), h("span", { "aria-hidden": "true" }, "×")),
    h("div", { className: "fuyu-shot__window", style: { height: size.height } }, h("div", { className: "plugin-slot", "data-slot": WINDOW_SLOT }, h(item.component, { windowId: item.windowId ?? item.id, title, kind: item.kind }))),
  );
}

export function Settings({ items, onError }) {
  const light = shot.theme === "light" ? " settings-stage--light island-light" : "";
  const sections = items.map(({ item }, index) => h(Boundary, { key: item.id ?? index, onError }, slotOf(SETTINGS_SLOT, item.component)));
  return h(
    "div",
    { className: "settings-stage fuyu-shot-settings" + light },
    h("div", { className: "plugin-dialog", style: { width: sizes.settings } }, h("div", { className: "plugin-dialog__body" }, h("div", { className: "plugin-detail__settings" }, h("div", { className: "plugin-detail__sections" }, sections)))),
  );
}
`;
