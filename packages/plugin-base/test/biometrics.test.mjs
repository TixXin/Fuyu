import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { PluginBiometrics } from "../src/host/biometrics.mjs";
import { NON_REPLACEABLE_SERVICES } from "../src/host/builtins.mjs";
import { Services } from "../src/host/services.mjs";
import { BIOMETRICS_TIMEOUT_SECONDS, biometricsV1 } from "../src/services.mjs";

function setup(rpc = null) {
  const ctx = new Context();
  const services = new Services();
  services.install(ctx);
  const biometrics = new PluginBiometrics({ services });
  const dispose = biometrics.install(ctx);
  if (rpc) biometrics.attach(rpc);
  return { ctx, services, biometrics, dispose };
}

test("biometrics/v1 forwards host calls to Rust RPC with trimmed reason and default fallback", async () => {
  const seen = [];
  const rpc = {
    call(method, params, options) {
      seen.push({ method, params, options });
      if (method === "pluginKernel.biometricsAvailable") {
        return Promise.resolve({ available: true, kind: "touch-id", label: "Touch ID", devicePasscodeFallback: true });
      }
      return Promise.resolve({ verified: true, error: null });
    },
  };
  const { services, dispose } = setup(rpc);

  const avail = await services.invoke("biometrics/v1", "available", undefined, { plugin: "@ann/auth" });
  assert.deepEqual(avail, { available: true, kind: "touch-id", label: "Touch ID", devicePasscodeFallback: true });

  const auth = await services.invoke("biometrics/v1", "authenticate", { reason: "  Unlock vault  " }, { plugin: "@ann/auth" });
  assert.deepEqual(auth, { verified: true, error: null });

  const strict = await services.invoke("biometrics/v1", "authenticate", { reason: "Approve", allowDevicePasscode: false }, { plugin: "@ann/auth" });
  assert.deepEqual(strict, { verified: true, error: null });

  assert.equal(seen.length, 3);
  assert.deepEqual(seen[0], { method: "pluginKernel.biometricsAvailable", params: { plugin: "@ann/auth" }, options: undefined });
  assert.deepEqual(seen[1], {
    method: "pluginKernel.biometricsAuthenticate",
    params: { plugin: "@ann/auth", reason: "Unlock vault", allowDevicePasscode: true },
    options: { timeoutMs: (BIOMETRICS_TIMEOUT_SECONDS + 5) * 1000 },
  });
  assert.deepEqual(seen[2], {
    method: "pluginKernel.biometricsAuthenticate",
    params: { plugin: "@ann/auth", reason: "Approve", allowDevicePasscode: false },
    options: { timeoutMs: (BIOMETRICS_TIMEOUT_SECONDS + 5) * 1000 },
  });

  dispose();
});

test("biometrics/v1 refuses window callers, invalid params, and disconnected RPC", async () => {
  const { services, dispose } = setup(null);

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
    () => services.invoke("biometrics/v1", "authenticate", { reason: "x".repeat(201) }, { plugin: "@ann/auth" }),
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
