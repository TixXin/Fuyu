import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { PEER_WINDOW } from "../src/protocol.mjs";
import { PluginAccounts } from "../src/host/accounts.mjs";
import { PluginBiometrics } from "../src/host/biometrics.mjs";
import { PeerHub, UNAVAILABLE } from "../src/host/peer.mjs";
import { PluginSecrets } from "../src/host/secrets.mjs";
import { Services } from "../src/host/services.mjs";

test("UNAVAILABLE lists tray and uri and removes the obsolete secrets accessor stub", () => {
  assert.equal(UNAVAILABLE.includes("secrets"), false);
  assert.equal(UNAVAILABLE.includes("tray"), true);
  assert.equal(UNAVAILABLE.includes("uri"), true);
});

test("sensitive services are hidden from restricted peers and reject direct requests", async () => {
  const ctx = new Context();
  const services = new Services();
  services.install(ctx);
  new PluginSecrets({ services }).install(ctx);
  new PluginAccounts({ services }).install(ctx);
  new PluginBiometrics({ services }).install(ctx);

  const visible = new PeerHub().hostServiceNames(services);
  for (const [service, method, params] of [
    ["secrets/v1", "list", {}],
    ["secrets/v1", "get", { name: "token" }],
    ["secrets/v1", "set", { name: "token", value: "abc" }],
    ["secrets/v1", "remove", { name: "token" }],
    ["accounts/v1", "status", {}],
    ["accounts/v1", "signOut", {}],
    ["accounts/v1", "request", { url: "https://example.com" }],
    ["accounts/v1", "signIn", { provider: { authorizeUrl: "https://example.com/auth", exchangeUrl: "https://example.com/tok", clientId: "x" } }],
    ["biometrics/v1", "permissions", {}],
    ["biometrics/v1", "available", {}],
    ["biometrics/v1", "authenticate", { reason: "Unlock vault" }],
  ]) {
    assert.equal(visible.includes(service), false, service);
    await assert.rejects(
      services.callFromWindow({ service, method, params }, PEER_WINDOW, "@ann/hand"),
      (error) => error.code === "restricted" && /installed by hand/.test(error.message) && !/its window asks/.test(error.message),
      `${service}.${method} from peer should reject with restricted`,
    );
    await assert.rejects(
      services.callFromWindow({ service, method, params }, "settings", "@ann/hand"),
      (error) => error.code === "forbidden" && /its window asks/.test(error.message),
      `${service}.${method} from a UI window should still reject with forbidden`,
    );
  }
});
