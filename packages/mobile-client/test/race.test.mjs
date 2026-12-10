import assert from "node:assert/strict";
import { test } from "node:test";
import { RaceError, raceLinks } from "../src/index.mjs";

const lan = { kind: "lan", url: "ws://192.168.1.5:47821/ws" };
const tailscale = { kind: "tailscale", url: "ws://100.101.1.2:47821/ws" };
const relay = { kind: "relay", url: "wss://relay.example.com/ws", room: "room-0001" };

function scripted(plan) {
  const closed = [];
  const dial = (candidate, signal) => new Promise((resolve, reject) => {
    const step = plan[candidate.kind];
    signal.addEventListener("abort", () => reject(new Error("aborted")));
    setTimeout(() => (step.ok ? resolve({ kind: candidate.kind }) : reject(new Error(step.reason ?? "refused"))), step.after);
  });
  return { dial, closed, close: (link) => closed.push(link.kind) };
}

test("LAN wins when it answers first", async () => {
  const run = scripted({ lan: { ok: true, after: 5 }, tailscale: { ok: true, after: 1 }, relay: { ok: true, after: 1 } });
  const won = await raceLinks([lan, tailscale, relay], { ...run, directTimeoutMs: 200 });
  assert.equal(won.kind, "lan");
  assert.deepEqual(run.closed.sort(), ["relay", "tailscale"]);
});

test("a failed LAN falls back to Tailscale, then to the relay", async () => {
  const viaTailscale = await raceLinks([lan, tailscale, relay], { ...scripted({ lan: { ok: false, after: 1 }, tailscale: { ok: true, after: 5 }, relay: { ok: true, after: 1 } }), directTimeoutMs: 200 });
  assert.equal(viaTailscale.kind, "tailscale");
  const viaRelay = await raceLinks([lan, tailscale, relay], { ...scripted({ lan: { ok: false, after: 1 }, tailscale: { ok: false, after: 2 }, relay: { ok: true, after: 3 } }), directTimeoutMs: 200 });
  assert.equal(viaRelay.kind, "relay");
});

test("a LAN that hangs past its budget gives way to the relay", async () => {
  const started = Date.now();
  const won = await raceLinks([lan, relay], { ...scripted({ lan: { ok: true, after: 2000 }, relay: { ok: true, after: 5 } }), directTimeoutMs: 60 });
  assert.equal(won.kind, "relay");
  assert.ok(Date.now() - started < 1000);
});

test("everything failing rejects with every reason", async () => {
  await assert.rejects(
    raceLinks([lan, tailscale, relay], scripted({ lan: { ok: false, after: 1, reason: "ECONNREFUSED" }, tailscale: { ok: false, after: 1 }, relay: { ok: false, after: 1, reason: "UNAUTHORIZED" } })),
    (error) => error instanceof RaceError && error.failures.length === 3 && /ECONNREFUSED/.test(error.message) && /UNAUTHORIZED/.test(error.message),
  );
  await assert.rejects(raceLinks([], {}), RaceError);
});

test("the overall deadline stops a race that never settles", async () => {
  await assert.rejects(raceLinks([relay], { ...scripted({ relay: { ok: true, after: 5000 } }), overallTimeoutMs: 50 }), /timed out|aborted/);
});
