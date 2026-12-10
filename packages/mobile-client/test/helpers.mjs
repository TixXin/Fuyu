import { createIdentity, DesktopGateway } from "../src/index.mjs";

export async function memoryDesktop({ handlers = {}, devices = [], now } = {}) {
  const identity = await createIdentity();
  const changes = [];
  const gateway = new DesktopGateway({
    identity,
    desktop: { id: "desk-0001", name: "Mac" },
    devices,
    handlers: { echo: async (params) => params, ...handlers },
    now,
    onDevicesChanged: (list) => changes.push(list),
  });
  return { identity, gateway, changes, desktop: { id: "desk-0001", publicKey: identity.publicKey } };
}

export function memoryLink(gateway, { id = "d1", kind = "lan", shared = false } = {}) {
  const link = { id, kind, shared, sent: [], closed: null };
  link.send = (envelope) => link.sent.push(envelope);
  link.close = (code, reason) => {
    link.closed = { code, reason };
  };
  link.conn = gateway.attach(link);
  return link;
}

export function waitFor(check, { timeoutMs = 3000, stepMs = 10 } = {}) {
  return new Promise((resolve, reject) => {
    const started = Date.now();
    const tick = () => {
      const value = check();
      if (value) return resolve(value);
      if (Date.now() - started > timeoutMs) return reject(new Error("timed out waiting"));
      setTimeout(tick, stepMs);
      return undefined;
    };
    tick();
  });
}
