import { serviceError } from "../host/services.mjs";
import { isServiceDefinition } from "../services.mjs";

export const nameOf = (service) => (typeof service === "string" ? service : service?.name);

function copy(value) {
  if (value === undefined) return undefined;
  try {
    return structuredClone(value);
  } catch {
    return value;
  }
}

export function provideFake(ctx, definition, impl, { calls, busy }) {
  if (!isServiceDefinition(definition)) throw new TypeError("a fake service needs the definition defineService() returned");
  const own = impl ?? {};
  const unknown = Object.keys(own).filter((key) => !Object.hasOwn(definition.methods, key));
  if (unknown.length > 0) throw new TypeError(`${definition.name} has no method ${unknown.join(", ")}`);
  const methods = {};
  for (const method of Object.keys(definition.methods)) {
    methods[method] = (params, caller) => {
      calls.push({ service: definition.name, method, params: copy(params), plugin: caller?.plugin ?? null, window: caller?.window ?? null });
      const run = own[method];
      if (typeof run !== "function") {
        return Promise.reject(serviceError("not-faked", `${definition.name} ${method} has no fake in this test; give it one with host.provide(${definition.name}, { ${method}() {} })`));
      }
      return busy.track(`${definition.name} ${method}`, Promise.resolve().then(() => run.call(own, params, caller)));
    };
  }
  const provider = ctx.services.provide(definition, methods);
  return Object.freeze({
    name: definition.name,
    calls: (method) => calls.filter((call) => call.service === definition.name && (method === undefined || call.method === method)),
    emit: (event, data) => provider.emit(event, data),
    onInterest: (listener) => provider.onInterest(listener),
    dispose: () => provider.dispose(),
  });
}
