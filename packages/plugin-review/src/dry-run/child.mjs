import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { APP_HOST_EXTENSIONS, startHost } from "@fuyu/plugin-base/host";
import { APP_SERVICES } from "../app/services.mjs";

const [dir, id, seconds, out, ownedArg] = process.argv.slice(2);
const owned = new Set(ownedArg ? JSON.parse(ownedArg) : []);

async function kernelServices() {
  const empty = join(dir, "empty");
  mkdirSync(empty, { recursive: true });
  writeFileSync(join(empty, "plugins.yml"), "[]\n");
  const host = await startHost({ dir: empty });
  const names = new Set([...host.serviceHub.builtins.keys(), ...host.serviceHub.providers.keys()]);
  await host.stop();
  return names;
}

function empty() {
  const value = new Proxy(function () {}, {
    get(_target, key) {
      if (key === Symbol.iterator) return function* () {};
      if (key === Symbol.asyncIterator) return async function* () {};
      if (key === Symbol.toPrimitive) return () => "";
      if (key === "then") return undefined;
      if (key === "length" || key === "size") return 0;
      if (key === "toJSON") return () => null;
      return empty();
    },
    apply: () => empty(),
    construct: () => empty(),
    has: () => false,
    ownKeys: () => ["prototype"],
  });
  return value;
}

const taken = await kernelServices();
const stubs = {
  name: "dry-run-stubs",
  create: ({ services }) => ({
    install(ctx) {
      for (const definition of APP_SERVICES) {
        if (owned.has(definition.name) || taken.has(definition.name) || services.builtins.has(definition.name) || services.providers.has(definition.name)) continue;
        services.provideBuiltin(ctx, definition, Object.fromEntries(Object.keys(definition.methods).map((method) => [method, () => empty()])));
      }
    },
  }),
};

const finish = (result) => {
  writeFileSync(out, JSON.stringify({ format: "fuyu-plugin-dry-run/1", plugin: id, node: process.versions.node, ...result }));
  process.exit(0);
};

try {
  const host = await startHost({ dir, extensions: [...APP_HOST_EXTENSIONS, stubs], accessSaveMs: 3_600_000 });
  await host.settle();
  for (const name of host.status().find((plugin) => plugin.id === id)?.waitingFor ?? []) {
    if (host.ctx.reflect._getImpl(name, true)) continue;
    const accessor = name.replace(/[.-]([a-z])/g, (_, letter) => letter.toUpperCase());
    if (accessor !== name) host.ctx.reflect.accessor(accessor, { get: () => empty() });
    host.ctx.provide(name, empty());
  }
  await host.settle();
  const lazy = host.status().find((plugin) => plugin.id === id)?.state === "dormant";
  if (lazy) await host.activation.activate(id, "dry-run");
  await new Promise((resolve) => setTimeout(resolve, Number(seconds) * 1000));
  const status = host.status().find((plugin) => plugin.id === id) ?? null;
  finish({ state: status?.state ?? "missing", lazy, error: status?.error ?? status?.reason ?? null, applyMs: status?.usage?.applyMs ?? null, access: host.access(id) });
} catch (error) {
  finish({ state: "failed", lazy: false, error: String(error?.stack ?? error), applyMs: null, access: null });
}
