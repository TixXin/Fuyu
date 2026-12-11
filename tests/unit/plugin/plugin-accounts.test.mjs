import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { accountsV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { undeclaredHosts } from "../../../packages/plugin-base/src/host/accounts.mjs";
import { subscriberId } from "../../../packages/plugin-base/src/host/service-interest.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const PROVIDER = { authorizeUrl: "https://auth.example.com/authorize", exchangeUrl: "https://token.example.com/token", clientId: "fuyu" };

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const status = (account, signedIn) => ({ account: account ?? "default", signedIn, expiresAt: signedIn ? 9 : null, scopes: [] });
  const methods = {
    "pluginKernel.accountSignIn": ({ account }) => status(account, true),
    "pluginKernel.accountStatus": ({ account }) => status(account, false),
    "pluginKernel.accountRequest": () => {
      throw Object.assign(new Error("accounts/v1: default needs signing in again: invalid_grant"), { code: "expired" });
    },
    "pluginKernel.accountSignOut": ({ account }) => status(account, false),
  };
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined || !methods[message.method]) return;
    try {
      write({ id: message.id, result: await methods[message.method](message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return { rpc, asked: () => seen.filter((message) => message.method?.startsWith("pluginKernel.account")).map((message) => ({ ...message.params, rpc: message.method })) };
}

const manifest = (name, network) => JSON.stringify({
  name,
  version: "1.0.0",
  type: "module",
  license: "MIT",
  repository: `github:${name.slice(1).split("/")[0]}/plugin`,
  engines: { fuyu: ">=0.5.0" },
  fuyu: { manifest: 1, displayName: { "zh-CN": "a", en: "a" }, description: { "zh-CN": "a", en: "a" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", network },
});

const HOST = (key) => `import { defineService } from "@fuyu/plugin-base/services";
const accountsV1 = defineService("accounts/v1", { methods: { signIn: { timeoutMs: 330000 }, status: true, request: { timeoutMs: 60000 }, signOut: true }, events: { changed: true } });
export function apply(ctx) {
  globalThis.accountClients ??= {};
  globalThis.accountHeard ??= {};
  const heard = (globalThis.accountHeard[${JSON.stringify(key)}] = []);
  const client = ctx.services.get(accountsV1);
  globalThis.accountClients[${JSON.stringify(key)}] = client;
  client.on("changed", (data) => heard.push(data));
}
`;

async function open() {
  const dir = mkdtempSync(join(tmpdir(), "plugin-accounts-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  for (const [name, network] of [["cal", ["auth.example.com", "*.example.com"]], ["nonet", []]]) {
    mkdirSync(join(dir, name));
    writeFileSync(join(dir, name, "package.json"), manifest(`@ann/${name}`, network));
    writeFileSync(join(dir, name, "host.mjs"), HOST(name));
  }
  writeFileSync(join(dir, "plugins.yml"), ['- id: "@ann/cal"\n  source: dev\n  path: ./cal\n', '- id: "@ann/nonet"\n  source: dev\n  path: ./nonet\n'].join(""));
  const rust = fakeRust();
  const host = await startHost({ dir, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, rust, cal: globalThis.accountClients.cal, nonet: globalThis.accountClients.nonet, heard: globalThis.accountHeard };
}

test("a provider's hosts must be in the plugin's network list, a wildcard covering its subdomains", () => {
  assert.deepEqual(undeclaredHosts(PROVIDER, ["auth.example.com"]), ["token.example.com"]);
  assert.deepEqual(undeclaredHosts(PROVIDER, ["*.example.com"]), []);
  assert.deepEqual(undeclaredHosts(PROVIDER, null), [], "built-in plugins have no list to check");
});

test("accounts/v1 sends Rust the calling plugin's id, checks its network list and passes the codes back", async () => {
  const { host, rust, cal, nonet } = await open();
  assert.deepEqual(await cal.signIn({ provider: PROVIDER, account: "work", plugin: "@ann/nonet" }), { account: "work", signedIn: true, expiresAt: 9, scopes: [] });
  await assert.rejects(nonet.signIn({ provider: PROVIDER }), (error) => error.code === "forbidden" && /auth\.example\.com, token\.example\.com/.test(error.message));
  await assert.rejects(cal.request({ url: "https://api.example.com/v1/me" }), (error) => error.code === "expired");
  await assert.rejects(cal.request({ url: "https://evil.example.net/steal" }), (error) => error.code === "forbidden", "the account is only sent to hosts in the plugin's network list");
  assert.deepEqual(await cal.signOut({ account: "work" }), { account: "work", signedIn: false, expiresAt: null, scopes: [] });
  assert.deepEqual(rust.asked().map(({ rpc, plugin, account }) => [rpc, plugin, account]), [
    ["pluginKernel.accountSignIn", "@ann/cal", "work"],
    ["pluginKernel.accountRequest", "@ann/cal", null],
    ["pluginKernel.accountSignOut", "@ann/cal", "work"],
  ], "the plugin cannot name another plugin, and a refused sign-in never reaches Rust");
  await assert.rejects(Promise.resolve().then(() => host.serviceHub.windowCall("service.call", { service: "accounts/v1", method: "status", params: {} }, "settings")), (error) => error.code === "forbidden");
});

test("accounts/v1 tells only the owning plugin when its sign-in starts, runs out or ends, and says expired once", async () => {
  const { host, cal, heard } = await open();
  const windowHeard = [];
  host.serviceHub.attachWindows({ publish: (name, data) => windowHeard.push([name, data]), connected: () => [subscriberId("settings")] });
  host.serviceHub.windowCall("service.on", { service: "accounts/v1", event: "changed" }, "settings");
  await cal.signIn({ provider: PROVIDER, account: "work" });
  await assert.rejects(cal.request({ url: "https://api.example.com/v1/me" }), { code: "expired" });
  await assert.rejects(cal.request({ url: "https://api.example.com/v1/me" }), { code: "expired" });
  await cal.signOut({ account: "work" });
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.deepEqual(heard.cal, [
    { account: "work", signedIn: true, reason: "signed-in" },
    { account: "default", signedIn: true, reason: "expired" },
    { account: "work", signedIn: false, reason: "signed-out" },
  ]);
  assert.deepEqual(heard.nonet, [], "another plugin never learns who signed in where");
  assert.deepEqual(windowHeard, [], "windows never hear it either");
});
