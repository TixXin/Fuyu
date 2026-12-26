import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { createHello, createIdentity, DesktopGateway, finishHello } from "../../../packages/mobile-client/src/index.mjs";
import { approvalNotice, sessionNotice } from "../../../plugins/v3/official/mobile-bridge/src/pushText.ts";
import { readBook, writeBook } from "../../../plugins/v3/official/mobile-bridge/src/store.ts";
import { SurfaceHub } from "../../../plugins/v3/official/mobile-bridge/src/surfaces.ts";
import { TEXT } from "../../../plugins/v3/official/mobile-bridge/src/text.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-bridge-hardening-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function makeLink(gateway, { id, kind, shared = false }) {
  const sent = [];
  const link = {
    id,
    kind,
    shared,
    send: (envelope) => sent.push(envelope),
    close: () => undefined,
  };
  const conn = gateway.attach(link);
  return { link, conn, sent };
}

async function handshakeOn(gateway, desktop, linkHandle, { identity, deviceId, deviceName, token, now } = {}) {
  const hello = await createHello({ identity, desktop, deviceId, deviceName, pairingToken: token, ...(now !== undefined ? { now } : {}) });
  await linkHandle.conn.receive(hello.envelope);
  const reply = linkHandle.sent.at(-1);
  const { channel, welcome } = await finishHello(hello.state, reply);
  await linkHandle.conn.receive(await channel.seal({ t: "ready" }, linkHandle.link.shared ? { to: desktop.id } : {}));
  return { channel, welcome };
}

async function rpcCall(desktop, linkHandle, channel, id, method, params) {
  const req = await channel.seal({ t: "req", id, m: method, p: params }, linkHandle.link.shared ? { to: desktop.id } : {});
  await linkHandle.conn.receive({ ...req, ...(linkHandle.link.shared ? { from: linkHandle.deviceId } : {}) });
  return channel.open(linkHandle.sent.at(-1));
}

test("S-08 (TS): SurfaceHub passes immutable deviceId to mobile-grants/v1 authorize and record and forwards audit deviceId", async () => {
  const authorized = [];
  const recorded = [];
  const grants = {
    surfaces: async () => ({ plugins: [] }),
    grants: async () => ({ grants: [{ pluginId: "builtin:test", read: true, write: true, control: true, builtin: true, updatedAt: 1 }] }),
    authorize: async (site) => {
      authorized.push(site);
      return { allowed: true };
    },
    record: async (site) => {
      recorded.push(site);
      return { allowed: true };
    },
    audit: async () => ({
      entries: [
        { at: 2, device: "Bob's iPhone", deviceId: "dev-immutable-01", pluginId: "builtin:test", level: "control", method: "act", outcome: "succeeded" },
        { at: 1, device: "Old Phone", pluginId: "builtin:test", level: "write", method: "put", outcome: "succeeded" },
      ],
    }),
    revoke: async () => ({ grants: [] }),
    on: () => () => undefined,
  };
  const hub = new SurfaceHub(grants);
  hub.addBuiltin({
    plugin: "builtin:test",
    surface: "panel",
    title: { "zh-CN": "测试", en: "Test" },
    card: null,
    events: ["tick"],
    methods: {
      act: { level: "control", run: (_params, caller) => ({ ok: true, caller }) },
    },
  });

  const desktopIdentity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const desktop = { id: "desk-s08-01", publicKey: desktopIdentity.publicKey, name: "Mac" };
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop,
    handlers: hub.handlers(),
  });
  hub.gateway = gateway;
  await hub.refreshGrants();

  const lan = makeLink(gateway, { id: "lan-1", kind: "lan" });
  const { token } = gateway.createPairingToken();
  const { channel } = await handshakeOn(gateway, desktop, lan, {
    identity: phoneIdentity,
    deviceId: "dev-immutable-01",
    deviceName: "Bob's iPhone",
    token,
  });

  const res = await rpcCall(desktop, lan, channel, 1, "surfaces.call", { plugin: "builtin:test", surface: "panel", method: "act" });
  assert.equal(res.ok, true);
  assert.equal(authorized.length, 1);
  assert.equal(authorized[0].device, "Bob's iPhone");
  assert.equal(authorized[0].deviceId, "dev-immutable-01");

  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(recorded.length, 1);
  assert.equal(recorded[0].device, "Bob's iPhone");
  assert.equal(recorded[0].deviceId, "dev-immutable-01");
  assert.equal(recorded[0].outcome, "succeeded");

  const sub = await rpcCall(desktop, lan, channel, 2, "surfaces.subscribe", { plugin: "builtin:test", surface: "panel" });
  assert.equal(sub.ok, true);
  assert.equal(authorized[1].deviceId, "dev-immutable-01");

  const audit = await hub.audit();
  assert.equal(audit.entries[0].deviceId, "dev-immutable-01");
  assert.equal("deviceId" in audit.entries[1], false);
});

test("S-08 (TS rename trace): renaming a paired phone preserves pairedName/previousName on disk, in grant labels, and in settings copy", async () => {
  let clock = Date.now();
  const authorized = [];
  const hub = new SurfaceHub({
    surfaces: async () => ({ plugins: [] }),
    grants: async () => ({ grants: [{ pluginId: "builtin:test", read: true, write: true, control: true, builtin: true, updatedAt: 1 }] }),
    authorize: async (site) => {
      authorized.push(site);
      return { allowed: true };
    },
    record: async () => ({ allowed: true }),
    audit: async () => ({ entries: [] }),
    revoke: async () => ({ grants: [] }),
    on: () => () => undefined,
  });
  hub.addBuiltin({
    plugin: "builtin:test",
    surface: "panel",
    title: null,
    card: null,
    events: [],
    methods: { act: { level: "control", run: () => ({ ok: true }) } },
  });

  const desktopIdentity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const desktop = { id: "desk-s08-rename", publicKey: desktopIdentity.publicKey, name: "Mac" };
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop,
    now: () => clock,
    handlers: hub.handlers(),
  });
  hub.gateway = gateway;
  await hub.refreshGrants();

  const { token } = gateway.createPairingToken();
  await handshakeOn(gateway, desktop, makeLink(gateway, { id: "l1", kind: "lan" }), {
    identity: phoneIdentity,
    deviceId: "phone-rename-9f3a1c",
    deviceName: "Bob's iPhone",
    token,
    now: clock,
  });
  assert.equal(gateway.listDevices()[0].name, "Bob's iPhone");
  assert.equal(gateway.listDevices()[0].pairedName, undefined);

  clock += 5000;
  const secondLink = makeLink(gateway, { id: "l2", kind: "lan" });
  const second = await handshakeOn(gateway, desktop, secondLink, {
    identity: phoneIdentity,
    deviceId: "phone-rename-9f3a1c",
    deviceName: "Alice's iPhone",
    now: clock,
  });
  await rpcCall(desktop, secondLink, second.channel, 1, "surfaces.call", { plugin: "builtin:test", surface: "panel", method: "act" });
  const afterFirst = gateway.listDevices()[0];
  assert.equal(afterFirst.name, "Alice's iPhone");
  assert.equal(afterFirst.pairedName, "Bob's iPhone");
  assert.equal(afterFirst.previousName, "Bob's iPhone");
  assert.equal(afterFirst.renamedAt, clock);

  const dir = join(scratch, "book");
  writeBook(dir, { desktopId: desktop.id, room: "r2-testroom0001", devices: gateway.listDevices() });
  const reloaded = readBook(dir);
  assert.equal(reloaded.devices[0].pairedName, "Bob's iPhone");
  assert.equal(reloaded.devices[0].previousName, "Bob's iPhone");
  assert.equal(reloaded.devices[0].renamedAt, clock);

  clock += 5000;
  const thirdLink = makeLink(gateway, { id: "l3", kind: "lan" });
  const { channel } = await handshakeOn(gateway, desktop, thirdLink, {
    identity: phoneIdentity,
    deviceId: "phone-rename-9f3a1c",
    deviceName: "Work Phone",
    now: clock,
  });
  await rpcCall(desktop, thirdLink, channel, 1, "surfaces.call", { plugin: "builtin:test", surface: "panel", method: "act" });
  const afterSecond = gateway.listDevices()[0];
  assert.equal(afterSecond.name, "Work Phone");
  assert.equal(afterSecond.pairedName, "Bob's iPhone");
  assert.equal(afterSecond.previousName, "Alice's iPhone");
  assert.equal(authorized.at(-1).deviceId, "phone-rename-9f3a1c");
  assert.ok(authorized.at(-1).device.includes("Work Phone") && authorized.at(-1).device.includes("Bob's iPhone"));

  assert.equal(typeof TEXT["zh-CN"].deviceRenamed, "function");
  assert.equal(typeof TEXT.en.deviceRenamed, "function");
  assert.ok(TEXT["zh-CN"].deviceRenamed("Bob's iPhone").includes("Bob's iPhone"));
  assert.ok(TEXT.en.deviceRenamed("Bob's iPhone").includes("Bob's iPhone"));
});

test("S-09 (TS): push summaries mask secrets, tokens, Authorization headers, and URL credentials without mutating toolInput", () => {
  const fake = {
    sk: ["sk", "live", "1234567890abcdef123456"].join("-"),
    ghp: ["ghp", "1234567890abcdefghijklmnop"].join("_"),
    githubPat: ["github", "pat", "11ABCDEFG0123456789abcdef"].join("_"),
    aws: ["AKIA", "IOSFODNN7EXAMPLE"].join(""),
    google: ["AIza", "SyDaGmWKa4JsXZ-abcdefghijk12345"].join(""),
    slack: ["xoxb", "123456789012", "abcdefghijklmnop"].join("-"),
    pem: ["MIIEvgIBADANBgkqhkiG", "9w0BAQEFAASCBKgw"].join(""),
  };
  const jwt = ["eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9", "eyJzdWIiOiIxMjM0NTY3ODkwIn0", "c2lnbmF0dXJlMTIzNDU2Nzg5MA"].join(".");
  const rawCommand = [
    `curl -H 'Authorization: Bearer ${fake.sk}'`,
    "-H 'Proxy-Authorization: Basic dXNlcjpwYXNzMTIzNDU='",
    "-u deploy:s3cr3tP4ss",
    "--api-key superSecretCliFlag99",
    "AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
    "https://alice:hunter2pw@api.example.com/v1/run?access_token=tok_query_987654321&safe=1",
  ].join(" ");
  const input = { command: rawCommand };
  const notice = approvalNotice(
    { id: 42, kind: "permission", agent: "claude", sessionId: "s-1", toolName: "Bash", toolInput: input },
    "Studio Mac",
    "zh",
  );
  assert.equal(input.command, rawCommand);
  for (const leaked of [
    fake.sk,
    "dXNlcjpwYXNzMTIzNDU=",
    "deploy:s3cr3tP4ss",
    "superSecretCliFlag99",
    "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
    "alice:hunter2pw",
    "tok_query_987654321",
  ]) {
    assert.equal(notice.body.includes(leaked), false, `leaked in approval body: ${leaked} -> ${notice.body}`);
  }
  assert.ok(notice.body.includes("[REDACTED]"));
  assert.ok(notice.body.includes("safe=1"));

  const replyText = [
    `JWT=${jwt}`,
    fake.ghp,
    fake.githubPat,
    fake.aws,
    fake.google,
    fake.slack,
    '{"client_secret":"jsonSecretValue42"}',
    `https://${fake.ghp}@github.com/org/repo.git`,
    `-----BEGIN ${"PRIVATE"} KEY-----\n${fake.pem}\n-----END ${"PRIVATE"} KEY-----`,
  ].join(" ");
  const turnDone = sessionNotice(
    "done",
    { provider: "codex", sessionId: "s-2", title: "Deploy check", lastReply: replyText },
    "Studio Mac",
    "en",
  );
  for (const leaked of [
    jwt,
    fake.ghp,
    fake.githubPat,
    fake.aws,
    fake.google,
    fake.slack,
    "jsonSecretValue42",
    fake.pem,
  ]) {
    assert.equal(turnDone.body.includes(leaked), false, `leaked in session body: ${leaked} -> ${turnDone.body}`);
  }

  const boundarySecret = ["sk", "proj", "boundary1234567890abcdefghij"].join("-");
  const straddling = approvalNotice(
    { id: 43, kind: "permission", agent: "claude", sessionId: "s-3", toolName: "Bash", toolInput: { command: `${"echo ".repeat(44)}${boundarySecret}` } },
    "Mac",
    "en",
  );
  assert.equal(straddling.body.includes("sk-proj-"), false, straddling.body);

  const benign = approvalNotice(
    { id: 44, kind: "permission", agent: "codex", sessionId: "s-4", toolName: "Bash", toolInput: { command: "git status /Users/demo/project" } },
    "Mac",
    "en",
  );
  assert.equal(benign.body, "Bash: git status /Users/demo/project");
});

test("S-11: SurfaceHub.call uses the current RPC session link rather than the first session of that deviceId", async () => {
  const seenLinks = [];
  const hub = new SurfaceHub({
    surfaces: async () => ({ plugins: [] }),
    grants: async () => ({ grants: [{ pluginId: "builtin:test", read: true, write: false, control: false, builtin: true, updatedAt: 1 }] }),
    authorize: async () => ({ allowed: true }),
    record: async () => ({ allowed: true }),
    audit: async () => ({ entries: [] }),
    revoke: async () => ({ grants: [] }),
    on: () => () => undefined,
  });
  hub.addBuiltin({
    plugin: "builtin:test",
    surface: "panel",
    title: null,
    card: null,
    events: [],
    methods: {
      inspect: {
        level: "read",
        run: (_params, caller) => {
          seenLinks.push(caller.link);
          return { link: caller.link };
        },
      },
    },
  });

  const desktopIdentity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const desktop = { id: "desk-s11-01", publicKey: desktopIdentity.publicKey, name: "Mac" };
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop,
    handlers: hub.handlers(),
  });
  hub.gateway = gateway;
  await hub.refreshGrants();

  const lanLink = makeLink(gateway, { id: "lan-first", kind: "lan", shared: false });
  const { token } = gateway.createPairingToken();
  const lanSession = await handshakeOn(gateway, desktop, lanLink, {
    identity: phoneIdentity,
    deviceId: "phone-dual-link",
    deviceName: "Dual Phone",
    token,
  });

  const relayLink = { ...makeLink(gateway, { id: "relay-second", kind: "relay", shared: true }), deviceId: "phone-dual-link" };
  const hello = await createHello({ identity: phoneIdentity, desktop, deviceId: "phone-dual-link", deviceName: "Dual Phone" });
  await relayLink.conn.receive({ ...hello.envelope, from: "phone-dual-link" });
  const relayDone = await finishHello(hello.state, relayLink.sent.at(-1));
  const readyEnv = await relayDone.channel.seal({ t: "ready" }, { to: desktop.id });
  await relayLink.conn.receive({ ...readyEnv, from: "phone-dual-link" });

  assert.equal(gateway.listDevices()[0].link, "lan");

  const overRelay = await rpcCall(desktop, relayLink, relayDone.channel, 1, "surfaces.call", {
    plugin: "builtin:test",
    surface: "panel",
    method: "inspect",
  });
  assert.equal(overRelay.ok, true);
  assert.equal(overRelay.r.link, "relay");

  const overLan = await rpcCall(desktop, lanLink, lanSession.channel, 2, "surfaces.call", {
    plugin: "builtin:test",
    surface: "panel",
    method: "inspect",
  });
  assert.equal(overLan.ok, true);
  assert.equal(overLan.r.link, "lan");
  assert.deepEqual(seenLinks, ["relay", "lan"]);
});
