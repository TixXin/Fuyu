import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { APP_HOST_EXTENSIONS, startHost } from "@fuyu/plugin-base/host";
import * as catalog from "@fuyu/plugin-services";

const [dir, id, seconds, out] = process.argv.slice(2);

async function kernelServices() {
  const empty = join(dir, "empty");
  mkdirSync(empty, { recursive: true });
  writeFileSync(join(empty, "plugins.yml"), "[]\n");
  const host = await startHost({ dir: empty });
  const names = new Set([...host.serviceHub.builtins.keys(), ...host.serviceHub.providers.keys()]);
  await host.stop();
  return names;
}

const taken = await kernelServices();
const stubs = {
  name: "dry-run-stubs",
  create: ({ services }) => ({
    install(ctx) {
      for (const definition of Object.values(catalog).filter((value) => catalog.isServiceDefinition(value))) {
        if (taken.has(definition.name) || services.builtins.has(definition.name) || services.providers.has(definition.name)) continue;
        services.provideBuiltin(ctx, definition, Object.fromEntries(Object.keys(definition.methods).map((method) => [method, () => null])));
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
  const lazy = host.status().find((plugin) => plugin.id === id)?.state === "dormant";
  if (lazy) await host.activation.activate(id, "dry-run");
  await new Promise((resolve) => setTimeout(resolve, Number(seconds) * 1000));
  const status = host.status().find((plugin) => plugin.id === id) ?? null;
  finish({ state: status?.state ?? "missing", lazy, error: status?.error ?? status?.reason ?? null, applyMs: status?.usage?.applyMs ?? null, access: host.access(id) });
} catch (error) {
  finish({ state: "failed", lazy: false, error: String(error?.stack ?? error), applyMs: null, access: null });
}
