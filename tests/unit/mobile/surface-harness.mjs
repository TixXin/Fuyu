import { mkdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const GRANTS_HOST = new URL("../../../src/desktop/ui/features/device-events/host/mobileGrantsHost.mjs", import.meta.url).href;

export function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const vault = new Map();
  const grants = new Map();
  const audit = [];
  const asked = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  const list = () => [...grants.values()];
  const denied = (message) => Object.assign(new Error(message), { code: "permission-denied" });
  const methods = {
    "pluginKernel.secretList": ({ plugin }) => ({ names: [...vault.keys()].filter((key) => key.startsWith(`${plugin}\n`)) }),
    "pluginKernel.secretGet": ({ plugin, name }) => ({ value: vault.get(`${plugin}\n${name}`) ?? null }),
    "pluginKernel.secretSet": ({ plugin, name, value }) => {
      vault.set(`${plugin}\n${name}`, value);
      return { names: [] };
    },
    "pluginKernel.secretRemove": ({ plugin, name }) => {
      vault.delete(`${plugin}\n${name}`);
      return { names: [] };
    },
    "mobileSurface.grants": () => ({ grants: list() }),
    "mobileSurface.audit": () => ({ entries: audit }),
    "mobileSurface.authorize": (site) => {
      asked.push(site);
      if (grants.get(site.pluginId)?.[site.level] !== true) {
        const { bucket: _bucket, ...entry } = site;
        if (site.level !== "read") audit.unshift({ ...entry, outcome: "denied" });
        throw denied(`${site.pluginId} has no ${site.level} grant`);
      }
      return { allowed: true };
    },
    "mobileSurface.revoke": ({ pluginId, level }) => {
      const grant = grants.get(pluginId);
      if (grant) grants.set(pluginId, { ...grant, ...(level === "read" ? { read: false, write: false, control: false } : { [level]: false }) });
      return { grants: list() };
    },
    "mobileSurface.record": (site) => {
      audit.unshift(site);
      return { allowed: true };
    },
  };
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    try {
      write({ id: message.id, result: await methods[message.method](message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message } });
    }
  });
  const grant = (pluginId, levels) => {
    grants.set(pluginId, { pluginId, read: false, write: false, control: false, builtin: pluginId.startsWith("builtin:"), updatedAt: 1, ...levels });
    write({ method: "event", params: { name: "mobileSurface.changed", data: { grants: list() } } });
  };
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }), grant, audit, asked };
}

export function freePort() {
  return new Promise((resolve) => {
    const server = createServer();
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

export async function until(check, timeoutMs = 5000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await check();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  return null;
}

export function writeGrantsBuiltin(dir) {
  mkdirSync(join(dir, "mobile-grants"), { recursive: true });
  writeFileSync(join(dir, "mobile-grants", "host.mjs"), `import { provideMobileGrantsService } from ${JSON.stringify(GRANTS_HOST)};\nexport const name = "mobile-grants";\nexport function apply(ctx) {\n  provideMobileGrantsService(ctx);\n}\n`);
  writeFileSync(join(dir, "builtins.json"), JSON.stringify({ format: 1, plugins: [{ id: "mobile-grants", kind: "essential", root: "mobile-grants", host: "host.mjs", provides: ["mobile-grants/v1"] }] }));
}
