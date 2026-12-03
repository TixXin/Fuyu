export const PAGE_SLOT = "island.page/v1";
export const BAR_SLOT = "island.collapsed/v1";
export const PAGE_SIZE = Object.freeze({ width: 792, height: 360 });

export const CORE_JS = `
import { Component, createElement as h } from "react";
import { shot } from "fuyu-shots:prelude";

export const PAGE_SLOT = ${JSON.stringify(PAGE_SLOT)};
export const BAR_SLOT = ${JSON.stringify(BAR_SLOT)};
const isFunction = (value) => typeof value === "function";
const list = (value) => (Array.isArray(value) ? value : []);

export function localized(value) {
  if (typeof value === "string") return value;
  if (value && typeof value === "object") return value[shot.locale] ?? value.en ?? value["zh-CN"] ?? "";
  return "";
}

export function createWorld(data, { live = false, onMissing = () => {}, onNote = () => {} } = {}) {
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
  const ctx = {
    slots: {
      add(name, item) {
        registered.push({ name, item });
        return async () => {};
      },
    },
    host: {
      call(method, params) {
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
    },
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
    for (const event of list(data.host?.events)) demo.publish(event.topic, event.data);
    for (const [service, entry] of Object.entries(services)) for (const event of list(entry?.events)) demo.serviceEvent(service, event.event, event.data);
  };
  return { ctx, registered, demo, deliver, unanswered, unansweredServices };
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
  const style = { width: shot.width ?? ${PAGE_SIZE.width}, height: shot.height ?? ${PAGE_SIZE.height} };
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
`;
