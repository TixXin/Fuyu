import { serviceError } from "../host/services.mjs";

const MAX_SECRETS = 32;

function listed(map) {
  return { names: [...map.keys()].sort() };
}

export class FakeRust {
  constructor({ busy }) {
    this.busy = busy;
    this.handlers = new Map();
    this.calls = [];
    this.secrets = new Map();
    this.biometricsGrants = new Set();
    this.hotkeys = [];
    this.extra = () => undefined;
  }

  secretsOf(plugin) {
    let map = this.secrets.get(plugin);
    if (!map) this.secrets.set(plugin, (map = new Map()));
    return map;
  }

  handle(method, handler) {
    this.handlers.set(method, handler);
  }

  call(method, params) {
    this.calls.push({ method, params: structuredClone(params ?? null) });
    return this.busy.track(`app ${method}`, Promise.resolve().then(() => this.answer(method, params ?? {})));
  }

  deliver(method, params) {
    const handler = this.handlers.get(method);
    if (!handler) throw new Error(`the host does not listen for ${method}`);
    return this.busy.track(`app event ${method}`, Promise.resolve().then(() => handler(params)));
  }

  answer(method, params) {
    const { plugin } = params;
    switch (method) {
      case "pluginKernel.secretList":
        return listed(this.secretsOf(plugin));
      case "pluginKernel.secretGet":
        return { value: this.secretsOf(plugin).get(params.name) ?? null };
      case "pluginKernel.secretSet": {
        const map = this.secretsOf(plugin);
        if (!map.has(params.name) && map.size >= MAX_SECRETS) throw serviceError("too-many", `a plugin keeps at most ${MAX_SECRETS} secrets`);
        map.set(params.name, params.value);
        return listed(map);
      }
      case "pluginKernel.secretRemove": {
        const map = this.secretsOf(plugin);
        map.delete(params.name);
        return listed(map);
      }
      case "pluginKernel.biometricsPermissions":
        return { granted: this.biometricsGrants.has(plugin) };
      case "pluginKernel.biometricsAvailable":
        return { available: false, kind: null, label: null, devicePasscodeFallback: false };
      case "pluginKernel.biometricsAuthenticate":
        if (!this.biometricsGrants.has(plugin)) throw serviceError("permission-denied", "biometrics/v1: user has not granted biometric verification");
        return { verified: false, error: "unavailable" };
      case "pluginKernel.windowOpen":
      case "pluginKernel.windowControl":
        return null;
      case "pluginKernel.syncHotkeys":
        this.hotkeys = structuredClone(params.bindings ?? []);
        return { conflicts: {} };
      default: {
        const extra = this.extra(method, params);
        if (extra) return extra.value;
        throw serviceError("no-method", `${method} is not part of the test host; this call needs the real Fuyu`);
      }
    }
  }
}
