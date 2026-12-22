import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { FakeClock } from "../../../packages/plugin-base/src/testing/clock.mjs";

export async function settled(turns = 20) {
  for (let i = 0; i < turns; i += 1) await Promise.resolve();
}

export function runOfficialHost(t, apply, { now = Date.now(), locale = "en", services = {}, dataDir, extras = {} } = {}) {
  const dir = dataDir ?? mkdtempSync(join(tmpdir(), "fuyu-official-host-"));
  if (!dataDir) t.after(() => rmSync(dir, { recursive: true, force: true }));
  const clock = new FakeClock(now);
  let skipped = 0;
  const realNow = Date.now;
  Date.now = () => clock.now() + skipped;
  t.after(() => {
    Date.now = realNow;
  });
  const handlers = new Map();
  const listeners = new Map();
  const published = [];
  const timer = (method, clear) => (callback, ms) => {
    const handle = clock[method](callback, ms);
    return async () => clock[clear](handle);
  };
  const ctx = {
    dataDir: dir,
    locale: { current: locale, onChange: () => () => {} },
    clients: {
      handle: (method, handler) => handlers.set(method, handler),
      publish: (topic, data) => published.push({ topic, data }),
    },
    commands: { register: () => {} },
    setTimeout: timer("setTimeout", "clearTimeout"),
    setInterval: timer("setInterval", "clearInterval"),
    services: {
      get: ({ name }) => {
        const methods = services[name];
        if (!methods) throw Object.assign(new Error(`${name} has no provider`), { code: "not-ready" });
        return {
          ...methods,
          on: (event, listener) => {
            const key = `${name}#${event}`;
            listeners.set(key, [...(listeners.get(key) ?? []), listener]);
            return async () => {};
          },
        };
      },
      provide: () => ({ emit() {}, async dispose() {} }),
    },
  };
  apply(Object.assign(ctx, extras));
  return {
    dir,
    published,
    call: async (method, params) => handlers.get(method)(params),
    emit: (service, event, data) => {
      for (const listener of listeners.get(`${service}#${event}`) ?? []) listener(data);
    },
    advance: async (ms) => {
      await clock.advance(ms);
      await settled();
    },
    sleep: (ms) => {
      skipped += ms;
    },
  };
}
