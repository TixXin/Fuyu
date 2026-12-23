import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { apply } from "../../../plugins/v3/official/antigravity-approval/src/host.ts";
import { layoutOf } from "../../../plugins/v3/official/antigravity-approval/src/install.ts";
import { METHODS } from "../../../plugins/v3/official/antigravity-approval/src/model.ts";
import { cliDecidesAlone, passesQuietly } from "../../../plugins/v3/official/antigravity-approval/src/policy.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const rateLimited = () => Object.assign(new Error("busy"), { code: "rate-limited" });

function island() {
  const shown = [];
  const open = new Map();
  let starts = [];
  return {
    shown,
    open,
    submit(request) {
      if (Buffer.byteLength(JSON.stringify(request.toolInput)) > 16 * 1024) return Promise.reject(Object.assign(new Error("too large"), { code: "bad-params" }));
      if ([request.sessionId, request.cwd ?? ""].some((value) => [...value].length > 256)) return Promise.reject(Object.assign(new Error("too long"), { code: "bad-params" }));
      starts = starts.filter((at) => Date.now() - at < 10_000);
      if (open.size >= 4 || starts.length >= 10) return Promise.reject(rateLimited());
      starts.push(Date.now());
      shown.push(request);
      return new Promise((resolve) => open.set(request, resolve));
    },
    answer(outcome) {
      const [request, resolve] = open.entries().next().value;
      open.delete(request);
      resolve(outcome);
      return request;
    },
  };
}

async function start(t, approvals, mode) {
  const home = mkdtempSync(join(tmpdir(), "fuyu-agy-queue-"));
  mkdirSync(join(home, ".gemini"));
  const before = { HOME: process.env.HOME, USERPROFILE: process.env.USERPROFILE };
  process.env.HOME = home;
  process.env.USERPROFILE = home;
  let dispose = async () => {};
  const host = runOfficialHost(t, apply, {
    services: { "approvals/v1": approvals, "ai/v1": { status: async () => ({ ready: false, local: false }) } },
    extras: { effect: (run) => (dispose = run()) },
  });
  t.after(async () => {
    await dispose();
    for (const [key, value] of Object.entries(before)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
    rmSync(home, { recursive: true, force: true });
  });
  await host.call(METHODS.setConfig, { mode });
  const { port, key } = JSON.parse(readFileSync(layoutOf(home).target, "utf8"));
  const ask = async (command, { session = "c", cwd } = {}) => {
    const body = JSON.stringify({ conversationId: session, ...(cwd ? { cwd } : {}), toolCall: { name: "run_command", args: { CommandLine: command } } });
    const response = await fetch(`http://127.0.0.1:${port}/pre-tool-use`, { method: "POST", headers: { "x-fuyu-key": key }, body });
    const text = await response.text();
    return text ? JSON.parse(text) : null;
  };
  return { host, ask };
}

async function until(check, what) {
  for (let turn = 0; turn < 400; turn += 1) {
    if (check()) return;
    await new Promise((resolve) => setImmediate(resolve));
    if (turn > 50) await new Promise((resolve) => setTimeout(resolve, 5));
  }
  assert.fail(what);
}

test("many commands that need approval at once are all asked one by one", async (t) => {
  const cards = island();
  const { host, ask } = await start(t, cards, "strict");
  const commands = Array.from({ length: 14 }, (_, index) => `npm install package-${index}`);
  const replies = commands.map((command, index) => ask(command, { session: `s${index}` }));
  const answered = [];
  for (let index = 0; index < commands.length; index += 1) {
    let turns = 0;
    await until(() => {
      turns += 1;
      if (cards.open.size === 0 && turns % 20 === 0) void host.advance(1_000);
      return cards.open.size > 0;
    }, `card ${index} shows`);
    assert.ok(cards.open.size <= 4);
    answered.push(cards.answer({ decision: "deny", message: "no" }).toolInput.command);
  }
  assert.deepEqual([...answered].sort(), [...commands].sort());
  for (const reply of await Promise.all(replies)) assert.deepEqual(reply, { decision: "deny", reason: "no" });
});

test("one session has one card at a time and the next follows its answer", async (t) => {
  const cards = island();
  const { ask } = await start(t, cards, "strict");
  const first = ask("npm install one");
  await until(() => cards.open.size === 1, "the first card shows");
  const second = ask("npm install two");
  const other = ask("npm install three", { session: "other" });
  await until(() => cards.open.size === 2, "the other session is not held up");
  assert.deepEqual(cards.shown.map((item) => item.toolInput.command), ["npm install one", "npm install three"]);
  cards.answer({ decision: "allow" });
  assert.deepEqual(await first, { decision: "allow" });
  await until(() => cards.shown.length === 3, "the next card shows");
  cards.answer({ decision: "allow" });
  cards.answer({ decision: "deny" });
  assert.deepEqual(await other, { decision: "allow" });
  assert.equal((await second).decision, "deny");
});

test("a very long command is asked about with its start, its end and its full length", async (t) => {
  const cards = island();
  const { ask } = await start(t, cards, "strict");
  for (const filler of ["x", "\u0001", "字", "\ud800"]) {
    const command = `npm install first ${filler.repeat(40_000)} last-word`;
    const reply = ask(command, { session: "s".repeat(400), cwd: `/repo/${"d".repeat(400)}/app` });
    await until(() => cards.open.size === 1, "the card shows");
    const request = cards.answer({ decision: "allow" });
    assert.deepEqual(await reply, { decision: "allow" });
    const lines = request.toolInput.command.split("\n");
    assert.match(lines[0], new RegExp(String(command.length)));
    assert.ok(lines[1].startsWith("npm install first "));
    assert.ok(lines.at(-1).endsWith(" last-word"));
    assert.ok(request.cwd.endsWith("/app"));
  }
});

test("a long command is judged by all of it", () => {
  const options = { skipReadOnly: true, allowPrefixes: ["npm test"] };
  assert.equal(passesQuietly(`echo ${"x".repeat(10_000)}`, options), true);
  assert.equal(passesQuietly(`echo ${"x".repeat(10_000)}; npm publish`, options), false);
  assert.equal(passesQuietly(`npm test ${"x".repeat(17_000)}`, options), false);
  assert.equal(cliDecidesAlone(`npm test ${"x".repeat(17_000)}`, { alwaysProceed: false, allow: ["npm test"], deny: [] }), false);
});

test("without an answer each mode does what it says", async (t) => {
  for (const [mode, decision] of [["strict", "deny"], ["triage", undefined]]) {
    await t.test(mode, async (t) => {
      const cards = island();
      const { host, ask } = await start(t, cards, mode);
      const reply = ask("rm -rf dist");
      await until(() => cards.open.size === 1, "the card shows");
      cards.answer({ decision: "ask", reason: "timeout" });
      const result = await reply;
      assert.equal(result?.decision, decision);
      if (result) assert.match(result.reason, /nobody answered/);
      assert.equal((await host.call(METHODS.state)).recent[0].verdict, mode === "strict" ? "unanswered" : "ask");
    });
  }
});

test("a card nobody touches is answered before the hook stops waiting", async (t) => {
  const cards = island();
  const { host, ask } = await start(t, cards, "strict");
  const reply = ask("npm install");
  await until(() => cards.open.size === 1, "the card shows");
  let done = false;
  void reply.then(() => (done = true));
  await host.advance(118_000);
  await host.advance(19_000);
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.equal(done, false);
  await host.advance(1_000);
  const result = await reply;
  assert.equal(result.decision, "deny");
  assert.match(result.reason, /nobody answered/);
});

test("a command whose turn never comes is refused with a reason", async (t) => {
  for (const mode of ["strict", "triage"]) {
    await t.test(mode, async (t) => {
      let tries = 0;
      const { host, ask } = await start(t, { submit: async () => { tries += 1; throw rateLimited(); } }, mode);
      const reply = ask("rm -rf dist");
      await until(() => tries === 1, "it is submitted");
      await host.advance(117_000);
      assert.ok(tries > 100);
      await host.advance(1_000);
      const result = await reply;
      assert.equal(result.decision, "deny");
      assert.match(result.reason, /waiting for approval/);
      const before = tries;
      await host.advance(5_000);
      assert.equal(tries, before);
    });
  }
});

test("a card that could not be shown is refused with a reason, and handing back still hands back", async (t) => {
  let next = async () => { throw Object.assign(new Error("broken"), { code: "failed" }); };
  const { ask } = await start(t, { submit: () => next() }, "strict");
  const failed = await ask("npm install");
  assert.equal(failed.decision, "deny");
  assert.match(failed.reason, /could not show/);
  next = async () => ({ decision: "ask" });
  assert.equal(await ask("npm install"), null);
  next = async () => { throw Object.assign(new Error("off"), { code: "not-ready" }); };
  assert.equal(await ask("npm install"), null);
});
