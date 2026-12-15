import assert from "node:assert/strict";
import { test } from "node:test";
import { restrictedCapabilitiesOf, willInstallRestricted } from "../../../src/desktop/ui/windows/settings/pluginRestrictedPreview.ts";

test("willInstallRestricted partitions official market, verified-market files, team sources, and untrusted files", () => {
  assert.equal(willInstallRestricted({ kind: "install", confirmation: {} }), false);
  assert.equal(willInstallRestricted({ kind: "install", confirmation: { origin: { id: "team-a", name: "Team A" } } }), true);
  assert.equal(willInstallRestricted({ kind: "update", confirmation: { origin: { id: "team-a", name: "Team A" } } }), true);
  assert.equal(willInstallRestricted({ kind: "file", confirmation: {}, signature: { status: "verified-market", blocked: false } }), false);
  assert.equal(willInstallRestricted({ kind: "file", confirmation: {}, signature: { status: "verified-author", blocked: false } }), true);
  assert.equal(willInstallRestricted({ kind: "file", confirmation: {}, signature: { status: "missing", blocked: false } }), true);
  assert.equal(willInstallRestricted({ kind: "file", confirmation: {}, signature: { status: "mismatch", blocked: false } }), true);
  assert.equal(willInstallRestricted({ kind: "file", confirmation: {}, signature: { status: "missing", blocked: true } }), false);
});

test("willInstallRestricted is false for a plugin the user already trusts, because installing over it keeps the trust", () => {
  assert.equal(willInstallRestricted({ kind: "update", confirmation: { origin: { id: "team-a", name: "Team A" }, alreadyTrusted: true } }), false);
  assert.equal(willInstallRestricted({ kind: "file", confirmation: { alreadyTrusted: true }, signature: { status: "missing", blocked: false } }), false);
});

test("restrictedCapabilitiesOf reports only capabilities blocked in the restricted host", () => {
  const items = restrictedCapabilitiesOf({
    replaces: ["translator/v1"],
    provides: ["translator/v1", "acme.helper/v1"],
    permissions: ["system:audio", "approvals:decide", "biometrics:authenticate", "network:fetch", "system:read"],
    slots: ["island.page/v1", "plugin-window.view/v1", "tray.card/v1"],
    inject: { required: ["windows", "secrets/v1", "process"], optional: ["accounts/v1", "tray", "logger"] },
    binaries: ["helper-bin"],
    nodeApis: ["node:child_process", "fs", "node:crypto"],
  });

  assert.deepEqual(items, [
    { kind: "replaces", detail: ["translator/v1"] },
    { kind: "provides", detail: ["acme.helper/v1"] },
    { kind: "permissions", detail: ["system:audio", "approvals:decide", "biometrics:authenticate"] },
    { kind: "windows", detail: ["plugin-window.view/v1", "tray.card/v1", "windows", "tray"] },
    { kind: "binaries", detail: ["helper-bin"] },
    { kind: "secrets", detail: ["secrets/v1", "accounts/v1"] },
    { kind: "hostApis", detail: ["process"] },
    { kind: "nodeApis", detail: ["child_process", "fs"] },
  ]);

  assert.deepEqual(
    restrictedCapabilitiesOf({
      replaces: [],
      provides: [],
      permissions: ["network:fetch"],
      slots: ["island.page/v1"],
      inject: { required: [], optional: [] },
      binaries: [],
      nodeApis: ["node:crypto"],
    }),
    [],
  );
});
