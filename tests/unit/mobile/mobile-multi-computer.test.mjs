import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { loadPhone, phoneNetwork, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();
const { parsePairedList, readPairedList } = await import("../../../src/mobile/src/core/pairStore.ts");
const { Outbox } = await import("../../../src/mobile/src/core/outbox.ts");
const { buildComputerGroups, onlineSummary, orderComputers, wasBusyBeforeOffline } = await import("../../../src/mobile/src/ui/home/computerGroups.ts");
const { tagApprovals } = await import("../../../src/mobile/src/ui/approvals/taggedApprovals.ts");

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitFor(check, timeoutMs = 5000) {
  const started = Date.now();
  while (!check()) {
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await sleep(10);
  }
}

async function deskRig(t, id, name) {
  const identity = await createIdentity();
  const desktop = { id, name };
  const executed = [];
  const gateway = new DesktopGateway({
    identity,
    desktop,
    handlers: {
      "desktop.about": () => ({ name, protocol: 1, methods: [] }),
      echo: () => ({ from: name }),
      "control.sendPrompt": (params) => {
        executed.push(params.text);
        return { accepted: true };
      },
    },
  });
  const server = startDirectServer({ gateway, desktopId: id, host: "127.0.0.1" });
  const port = await server.ready;
  t.after(() => server.close());
  const code = () => {
    const { token, expiresAt } = gateway.createPairingToken();
    return encodePairing({ desktop: { id, publicKey: identity.publicKey, name }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt });
  };
  return { id, name, code, executed, gateway };
}

async function freshPhone(t) {
  secureStore.clear();
  resumeLog.clear();
  phoneNetwork.set("WIFI");
  const phone = new Connection();
  await phone.load();
  t.after(() => phone.forget());
  return phone;
}

const live = (phone, id) => phone.snapshot().computers.find((item) => item.id === id)?.state;

test("a phone with the old single pairing record picks it up as its first computer and drops the old key", async (t) => {
  const mac = await deskRig(t, "desk-multi-001", "Studio Mac");
  const first = await freshPhone(t);
  assert.equal(await first.pair(mac.code()), true);
  const stored = JSON.parse(secureStore.get("fuyu.paired.v2"));
  assert.equal(stored.length, 1);

  const legacy = stored[0];
  secureStore.delete("fuyu.paired.v2");
  secureStore.set("fuyu.paired.v1", JSON.stringify(legacy));
  const upgraded = new Connection();
  t.after(() => upgraded.forget());
  await upgraded.load();
  assert.deepEqual(upgraded.snapshot().computers.map((item) => item.id), ["desk-multi-001"]);
  await waitFor(() => live(upgraded, "desk-multi-001") === "online");
  assert.equal(secureStore.has("fuyu.paired.v1"), false, "the old record is removed once the list exists");
  assert.equal(JSON.parse(secureStore.get("fuyu.paired.v2")).length, 1);
  assert.deepEqual(await upgraded.rpc.request("echo", {}), { from: "Studio Mac" }, "no new pairing was needed");
});

test("the stored list ignores broken entries and repeats of the same computer", async () => {
  const good = { desktop: { id: "a", name: "A" }, endpoints: { lan: [], tailscale: [] }, pairedAt: 1, onboarded: true };
  assert.deepEqual(parsePairedList([good, { desktop: {} }, null, { ...good, pairedAt: 2 }, "x"], null), [good]);
  assert.deepEqual(parsePairedList(undefined, good), [good]);
  assert.deepEqual(parsePairedList([], good), [], "an empty new list wins over a leftover old record");
  assert.deepEqual(parsePairedList(null, null), []);
  secureStore.clear();
  assert.deepEqual(await readPairedList(), []);
});

test("two computers stay connected at once, each answers for itself, and the first stays the focus", async (t) => {
  const mac = await deskRig(t, "desk-multi-001", "Studio Mac");
  const pc = await deskRig(t, "desk-multi-002", "Desk PC");
  const phone = await freshPhone(t);
  assert.equal(await phone.pair(mac.code()), true, phone.snapshot().error);
  assert.equal(await phone.pair(pc.code()), true, phone.snapshot().error);

  const snap = phone.snapshot();
  assert.deepEqual(snap.computers.map((item) => item.id), ["desk-multi-001", "desk-multi-002"]);
  assert.equal(snap.focusId, "desk-multi-001");
  assert.equal(snap.paired.desktop.name, "Studio Mac");
  assert.equal(onlineSummary(snap.computers).online, 2);
  assert.deepEqual(await phone.rpcFor("desk-multi-001").request("echo", {}), { from: "Studio Mac" });
  assert.deepEqual(await phone.rpcFor("desk-multi-002").request("echo", {}), { from: "Desk PC" });
  assert.equal(phone.rpcFor("desk-multi-404"), null);
  assert.deepEqual(await phone.rpc.request("echo", {}), { from: "Studio Mac" });
  assert.equal(snap.computers.every((item) => item.paired.onboarded === snap.computers[0].paired.onboarded), true, "a computer added later does not send the user back through onboarding");

  phone.focus("desk-multi-002");
  assert.equal(phone.snapshot().paired.desktop.name, "Desk PC");
  assert.deepEqual(await phone.rpc.request("echo", {}), { from: "Desk PC" });
});

test("one computer going away leaves the other online and comes back by itself", async (t) => {
  const mac = await deskRig(t, "desk-multi-001", "Studio Mac");
  const pc = await deskRig(t, "desk-multi-002", "Desk PC");
  const phone = await freshPhone(t);
  await phone.pair(mac.code());
  await phone.pair(pc.code());

  const before = phone.rpcFor("desk-multi-001");
  const seen = [];
  t.after(phone.subscribe(() => seen.push([live(phone, "desk-multi-001"), live(phone, "desk-multi-002")])));
  phone.rpcFor("desk-multi-002").link.ws.close();
  await waitFor(() => seen.some(([, second]) => second === "offline"));
  assert.deepEqual([...new Set(seen.map(([first]) => first))], ["online"], "the healthy computer never dropped");
  assert.equal(phone.rpcFor("desk-multi-001"), before, "the healthy computer kept its connection");
  assert.ok(phone.snapshot().computers[1].lastSeenAt, "the offline computer remembers when it was last seen");

  await waitFor(() => live(phone, "desk-multi-002") === "online");
  assert.deepEqual(await phone.rpcFor("desk-multi-002").request("echo", {}), { from: "Desk PC" });
  assert.ok(phone.snapshot().computers[1].epoch > phone.snapshot().computers[0].epoch, "a reconnected link gets a new epoch so listeners resubscribe");
});

test("unpairing one computer keeps the other, moves the focus and rewrites the stored list", async (t) => {
  const mac = await deskRig(t, "desk-multi-001", "Studio Mac");
  const pc = await deskRig(t, "desk-multi-002", "Desk PC");
  const phone = await freshPhone(t);
  await phone.pair(mac.code());
  await phone.pair(pc.code());
  const gone = [];
  t.after(phone.onForget((id) => gone.push(id)));

  await phone.forget("desk-multi-001");
  assert.deepEqual(gone, ["desk-multi-001"]);
  assert.deepEqual(phone.snapshot().computers.map((item) => item.id), ["desk-multi-002"]);
  assert.equal(phone.snapshot().focusId, "desk-multi-002");
  assert.equal(phone.rpcFor("desk-multi-001"), null);
  assert.deepEqual(JSON.parse(secureStore.get("fuyu.paired.v2")).map((item) => item.desktop.id), ["desk-multi-002"]);

  const restarted = new Connection();
  t.after(() => restarted.forget());
  await restarted.load();
  assert.deepEqual(restarted.snapshot().computers.map((item) => item.id), ["desk-multi-002"]);
  await waitFor(() => live(restarted, "desk-multi-002") === "online");

  await restarted.forget();
  assert.equal(restarted.snapshot().paired, null);
  assert.deepEqual(JSON.parse(secureStore.get("fuyu.paired.v2")), []);
});

test("messages go to the computer their session lives on, and a computer that is offline holds only its own", async (t) => {
  const mac = await deskRig(t, "desk-multi-001", "Studio Mac");
  const pc = await deskRig(t, "desk-multi-002", "Desk PC");
  const phone = await freshPhone(t);
  await phone.pair(mac.code());
  await phone.pair(pc.code());

  let next = 0;
  const outbox = new Outbox({
    sender: (desktopId) => {
      const client = phone.rpcFor(desktopId);
      return client ? (params) => client.request("control.sendPrompt", params) : null;
    },
    save: () => undefined,
    newId: () => `m-${++next}`,
  });
  t.after(phone.subscribe(() => void outbox.flush()));

  phone.setActive(false);
  phone.rpcFor("desk-multi-002").link.ws.close();
  await waitFor(() => live(phone, "desk-multi-002") === "offline");

  await outbox.submit({ desktopId: "desk-multi-001", provider: "claudeCode", sessionId: "s1" }, { text: "to the mac" });
  await outbox.submit({ desktopId: "desk-multi-002", provider: "claudeCode", sessionId: "s1" }, { text: "to the pc" });
  assert.deepEqual(mac.executed, ["to the mac"]);
  assert.deepEqual(pc.executed, []);
  assert.deepEqual(outbox.entries().map((entry) => [entry.desktopId, entry.params.text, entry.state]), [["desk-multi-002", "to the pc", "queued"]]);
  assert.equal(outbox.entries()[0].params.desktopId, undefined, "the computer id is never sent over the wire");

  phone.setActive(true);
  await waitFor(() => outbox.entries().length === 0);
  assert.deepEqual(pc.executed, ["to the pc"]);
  assert.deepEqual(mac.executed, ["to the mac"]);

  phone.setActive(false);
  phone.rpcFor("desk-multi-002").link.ws.close();
  await waitFor(() => live(phone, "desk-multi-002") === "offline");
  await outbox.submit({ desktopId: "desk-multi-002", provider: "codex", sessionId: "s9" }, { text: "waits" });
  await outbox.submit({ desktopId: "desk-multi-001", provider: "codex", sessionId: "s9" }, { text: "other computer" });
  assert.deepEqual(outbox.entries().map((entry) => entry.params.text), ["waits"]);
  outbox.dropDesktop("desk-multi-002");
  assert.deepEqual(outbox.entries(), [], "unpairing a computer drops what was waiting for it");
});

const computer = (id, state, extra = {}) => ({ id, state, paired: { desktop: { id, name: id } }, link: null, latencyMs: null, error: null, lastSeenAt: null, epoch: 1, ...extra });

test("computers that are reachable come first, the rest keep their pairing order below", () => {
  const list = [computer("a", "offline"), computer("b", "online"), computer("c", "idle"), computer("d", "connecting")];
  assert.deepEqual(orderComputers(list).map((item) => item.id), ["b", "d", "a", "c"]);
  assert.deepEqual(onlineSummary(list), { online: 1, total: 4 });
});

test("each computer's sessions are grouped on their own, needs-you first, and an offline computer with no list stays empty", () => {
  const session = (sessionId, light, updatedAt) => ({ sessionId, light, updatedAt });
  const lists = { a: [session("s1", "done", 5), session("s2", "working", 9), session("s3", "needs", 1)], b: [session("s1", "done", 2)] };
  const groups = buildComputerGroups([computer("a", "online"), computer("b", "offline"), computer("c", "offline")], (id) => lists[id], () => new Map());
  assert.deepEqual(groups.map((group) => [group.computer.id, group.live, group.known, group.sessions.map((item) => item.sessionId)]), [
    ["a", true, true, ["s3", "s2", "s1"]],
    ["b", false, true, ["s1"]],
    ["c", false, false, []],
  ]);
  const pending = buildComputerGroups([computer("a", "online")], () => [session("x", "done", 1), session("y", "done", 9)], () => new Map([["x", 2]]));
  assert.deepEqual(pending[0].sessions.map((item) => item.sessionId), ["x", "y"], "a pending approval lifts a session into needs-you");
  assert.equal(wasBusyBeforeOffline("working"), true);
  assert.equal(wasBusyBeforeOffline("needs"), true);
  assert.equal(wasBusyBeforeOffline("done"), false);
});

test("approvals from two computers never collide on their ids, and an offline computer's are not shown", () => {
  const ask = (id) => ({ id, kind: "permission", agent: "claude", sessionId: "s", cwd: null, toolName: "Bash", toolInput: {}, receivedAt: id, canDecide: true });
  const tagged = tagApprovals({ a: { approvals: [ask(1), ask(2)] }, b: { approvals: [ask(1)] }, c: { approvals: [ask(3)] } }, new Set(["a", "b"]));
  assert.equal(tagged.length, 3);
  assert.equal(new Set(tagged.map((item) => item.key)).size, 3);
  assert.deepEqual(tagged.map((item) => item.desktopId).sort(), ["a", "a", "b"]);
});
