import { Service } from "cordis";
import { tagPluginError } from "./connection.mjs";
import { sealService } from "./seal-service.mjs";

const ORIGINAL = Symbol.for("cordis.original");
const BRIDGE_MAP = new WeakMap();

export class HostBridge extends Service {
  constructor(ctx, bridge) {
    super(ctx, "host");
    BRIDGE_MAP.set(this, bridge);
    sealService(this);
  }

  call(method, params) {
    const bridge = BRIDGE_MAP.get(this[ORIGINAL] ?? this);
    const plugin = this.ctx.fiber.name;
    return Promise.resolve(bridge.call(plugin, method, params)).catch((error) => {
      throw tagPluginError(error, plugin);
    });
  }

  on(topic, listener) {
    const bridge = BRIDGE_MAP.get(this[ORIGINAL] ?? this);
    const plugin = this.ctx.fiber.name;
    return this.ctx.effect(
      () =>
        bridge.subscribe((message) => {
          if (message.plugin === plugin && message.topic === topic) listener(message.data);
        }),
      `ctx.host.on(${topic})`,
    );
  }
}

Object.freeze(HostBridge.prototype);

export function createBridge(call) {
  const listeners = new Set();
  return Object.freeze({
    call: (plugin, method, params) => call("plugin.call", { plugin, method, params }),
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    deliver(message) {
      for (const listener of listeners) listener(message);
    },
  });
}
