import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { Context } from "cordis";
import { PluginBiometrics } from "../src/host/biometrics.mjs";
import { NON_REPLACEABLE_SERVICES } from "../src/host/builtins.mjs";
import { startHost } from "../src/host/kernel.mjs";
import { Services } from "../src/host/services.mjs";
import { BIOMETRICS_TIMEOUT_SECONDS, biometricsV1 } from "../src/services.mjs";

const DECLARED_PLUGINS = {
  "@ann/auth": {
    permissions: ["biometrics:authenticate"],
    displayName: { "zh-CN": "2FA 验证码", en: "2FA Authenticator" },
  },
  "@ann/plain": {
    permissions: [],
    displayName: { "zh-CN": "普通插件", en: "Plain Plugin" },
  },
  "@ann/restricted": {
    restricted: true,
    permissions: ["biometrics:authenticate"],
    displayName: { "zh-CN": "手装插件", en: "Manual Plugin" },
  },
};

function setup(rpc = null, { plugins = DECLARED_PLUGINS, locale = "zh-CN" } = {}) {
  const ctx = new Context();
  const services = new Services();
  services.install(ctx);
  const biometrics = new PluginBiometrics({
    services,
    pluginOf: (id) => plugins[id] ?? null,
    getLocale: () => locale,
  });
  const dispose = biometrics.install(ctx);
  if (rpc) biometrics.attach(rpc);
  return { ctx, services, biometrics, dispose };
}

test("biometrics/v1 checks declared permission, reports grant status, and forwards trusted displayName to Rust RPC", async () => {
  const seen = [];
  let granted = true;
  const rpc = {
    call(method, params, options) {
      seen.push({ method, params, options });
      if (method === "pluginKernel.biometricsPermissions") {
        return Promise.resolve({ granted });
      }
      if (method === "pluginKernel.biometricsAvailable") {
        return Promise.resolve({ available: true, kind: "touch-id", label: "Touch ID", devicePasscodeFallback: true });
      }
      return Promise.resolve({ verified: true, error: null });
    },
  };
  const { services, dispose } = setup(rpc, { locale: "zh-CN" });

  const perms = await services.invoke("biometrics/v1", "permissions", undefined, { plugin: "@ann/auth" });
  assert.deepEqual(perms, { declared: true, granted: true });

  const undeclaredPerms = await services.invoke("biometrics/v1", "permissions", undefined, { plugin: "@ann/plain" });
  assert.deepEqual(undeclaredPerms, { declared: false, granted: false });

  granted = false;
  const ungrantedPerms = await services.invoke("biometrics/v1", "permissions", undefined, { plugin: "@ann/auth" });
  assert.deepEqual(ungrantedPerms, { declared: true, granted: false });

  const avail = await services.invoke("biometrics/v1", "available", undefined, { plugin: "@ann/auth" });
  assert.deepEqual(avail, { available: true, kind: "touch-id", label: "Touch ID", devicePasscodeFallback: true });

  const auth = await services.invoke("biometrics/v1", "authenticate", { reason: "  Unlock vault  " }, { plugin: "@ann/auth" });
  assert.deepEqual(auth, { verified: true, error: null });

  const strict = await services.invoke("biometrics/v1", "authenticate", { reason: "Approve", allowDevicePasscode: false }, { plugin: "@ann/auth" });
  assert.deepEqual(strict, { verified: true, error: null });

  assert.deepEqual(seen[3], { method: "pluginKernel.biometricsAvailable", params: { plugin: "@ann/auth" }, options: undefined });
  assert.deepEqual(seen[4], {
    method: "pluginKernel.biometricsAuthenticate",
    params: { plugin: "@ann/auth", displayName: "2FA 验证码", locale: "zh-CN", reason: "Unlock vault", allowDevicePasscode: true },
    options: { timeoutMs: (BIOMETRICS_TIMEOUT_SECONDS + 5) * 1000 },
  });
  assert.deepEqual(seen[5], {
    method: "pluginKernel.biometricsAuthenticate",
    params: { plugin: "@ann/auth", displayName: "2FA 验证码", locale: "zh-CN", reason: "Approve", allowDevicePasscode: false },
    options: { timeoutMs: (BIOMETRICS_TIMEOUT_SECONDS + 5) * 1000 },
  });

  dispose();
});

test("biometrics/v1 picks English displayName when host locale is en and falls back to plugin id", async () => {
  const seen = [];
  const rpc = {
    call(method, params) {
      seen.push({ method, params });
      return Promise.resolve({ verified: true, error: null });
    },
  };
  const { services, dispose } = setup(rpc, {
    locale: "en",
    plugins: {
      "@ann/auth": { permissions: ["biometrics:authenticate"], displayName: { "zh-CN": "2FA 验证码", en: "2FA Authenticator" } },
      "@ann/nameless": { permissions: ["biometrics:authenticate"], displayName: null },
    },
  });

  await services.invoke("biometrics/v1", "authenticate", { reason: "Unlock" }, { plugin: "@ann/auth" });
  await services.invoke("biometrics/v1", "authenticate", { reason: "Unlock" }, { plugin: "@ann/nameless" });

  assert.equal(seen[0].params.displayName, "2FA Authenticator");
  assert.equal(seen[0].params.locale, "en");
  assert.equal(seen[1].params.displayName, "@ann/nameless");

  dispose();
});

test("biometrics/v1 refuses undeclared plugins, restricted tier, window callers, invalid params, and disconnected RPC", async () => {
  const { services, dispose } = setup(null);

  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "Unlock" }, { plugin: "@ann/plain" }),
    (error) => error.code === "permission-undeclared" && error.data?.permission === "biometrics:authenticate",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "Unlock" }, { plugin: "@ann/unknown" }),
    (error) => error.code === "permission-undeclared",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "available", undefined, { plugin: "@ann/restricted" }),
    (error) => error.code === "restricted",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "Unlock" }, { plugin: "@ann/restricted" }),
    (error) => error.code === "restricted",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "available", undefined, { plugin: "@ann/auth", window: "island" }),
    (error) => error.code === "forbidden",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "Unlock" }, { window: "island" }),
    (error) => error.code === "forbidden",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "   " }, { plugin: "@ann/auth" }),
    (error) => error.code === "bad-params",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "x".repeat(121) }, { plugin: "@ann/auth" }),
    (error) => error.code === "bad-params",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "Unlock", allowDevicePasscode: "yes" }, { plugin: "@ann/auth" }),
    (error) => error.code === "bad-params",
  );
  await assert.rejects(
    () => services.invoke("biometrics/v1", "available", undefined, { plugin: "@ann/auth" }),
    (error) => error.code === "not-ready",
  );

  assert.ok(NON_REPLACEABLE_SERVICES.includes(biometricsV1.name));
  dispose();
});

test("biometrics/v1 preserves the kernel's structured retry delay", async () => {
  const { services, dispose } = setup({
    call: () => Promise.reject(Object.assign(new Error("Slow down"), {
      code: "rate-limited", data: { retryAfterMs: 42000 },
    })),
  });
  await assert.rejects(
    () => services.invoke("biometrics/v1", "authenticate", { reason: "Unlock" }, { plugin: "@ann/auth" }),
    (error) => error.code === "rate-limited" && error.data?.retryAfterMs === 42000,
  );
  dispose();
});

test("startHost wires package.json permissions and localized displayName into biometrics/v1 end-to-end", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-bio-host-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const write = (rel, body) => {
    const target = join(root, rel);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, typeof body === "string" ? body : JSON.stringify(body, null, 2));
  };

  const manifest = (name, permissions) => ({
    name,
    version: "0.1.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugins",
    engines: { fuyu: ">=0.3.11" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "安全令牌", en: "Safe Token" },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.png",
      categories: ["utilities"],
      host: "dist/host.js",
      inject: { required: ["biometrics/v1"] },
      ...(permissions ? { permissions } : {}),
    },
  });

  write(
    "data/plugins.yml",
    `- id: "@ann/granted"\n  source: dev\n  path: ../granted\n- id: "@ann/missing"\n  source: dev\n  path: ../missing\n`,
  );
  write("granted/package.json", manifest("@ann/granted", ["biometrics:authenticate"]));
  write("granted/icon.png", "png");
  write(
    "granted/dist/host.js",
    `import { biometricsV1 } from "@fuyu/plugin-base/services";
export const inject = ["biometrics/v1"];
export function apply(ctx) {
  const bio = ctx.services.get(biometricsV1);
  globalThis.__bioGranted = {
    permissions: () => bio.permissions(),
    authenticate: (reason) => bio.authenticate({ reason }),
  };
}
`,
  );
  write("missing/package.json", manifest("@ann/missing", null));
  write("missing/icon.png", "png");
  write(
    "missing/dist/host.js",
    `import { biometricsV1 } from "@fuyu/plugin-base/services";
export const inject = ["biometrics/v1"];
export function apply(ctx) {
  const bio = ctx.services.get(biometricsV1);
  globalThis.__bioMissing = {
    permissions: () => bio.permissions(),
    authenticate: (reason) => bio.authenticate({ reason }),
  };
}
`,
  );

  const calls = [];
  let userGranted = false;
  const rpc = {
    call(method, params) {
      calls.push({ method, params });
      if (method === "pluginKernel.biometricsPermissions") return Promise.resolve({ granted: userGranted });
      if (method === "pluginKernel.biometricsAuthenticate") {
        if (!userGranted) return Promise.reject(Object.assign(new Error("biometrics/v1: user has not granted"), { code: "permission-denied" }));
        return Promise.resolve({ verified: true, error: null });
      }
      return Promise.resolve(null);
    },
    handle() {
      return () => {};
    },
  };

  const host = await startHost({ dir: join(root, "data"), rpc, locale: "zh-CN", enableWorkerPool: false, memorySampling: false });
  t.after(() => host.stop());
  await host.settle();

  assert.deepEqual(await globalThis.__bioMissing.permissions(), { declared: false, granted: false });
  await assert.rejects(() => globalThis.__bioMissing.authenticate("解锁"), { code: "permission-undeclared" });

  assert.deepEqual(await globalThis.__bioGranted.permissions(), { declared: true, granted: false });
  await assert.rejects(() => globalThis.__bioGranted.authenticate("解锁"), { code: "permission-denied" });

  userGranted = true;
  assert.deepEqual(await globalThis.__bioGranted.permissions(), { declared: true, granted: true });
  assert.deepEqual(await globalThis.__bioGranted.authenticate("查看验证码"), { verified: true, error: null });

  const lastAuth = calls.filter((item) => item.method === "pluginKernel.biometricsAuthenticate").at(-1);
  assert.deepEqual(lastAuth.params, {
    plugin: "@ann/granted",
    displayName: "安全令牌",
    locale: "zh-CN",
    reason: "查看验证码",
    allowDevicePasscode: true,
  });
});
