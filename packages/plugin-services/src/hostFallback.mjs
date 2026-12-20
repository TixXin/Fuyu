import * as hostServices from "@fuyu/plugin-base/services";

export function unavailableServiceError(name, since) {
  return Object.assign(
    new Error(`${name} requires Fuyu ${since} or later (需要浮屿 ${since} 以上)`),
    { code: "unsupported", data: { service: name, since } },
  );
}

export function unavailableService(name, since) {
  const at = name.lastIndexOf("/v");
  const fail = () => {
    throw unavailableServiceError(name, since);
  };
  return Object.freeze({
    name,
    base: name.slice(0, at),
    version: Number(name.slice(at + 2)),
    get methods() {
      fail();
    },
    get events() {
      fail();
    },
  });
}

export function hostService(exportName, serviceName, since) {
  return hostServices[exportName] ?? unavailableService(serviceName, since);
}

export function hostValue(exportName, fallback) {
  return Object.hasOwn(hostServices, exportName) ? hostServices[exportName] : fallback;
}
