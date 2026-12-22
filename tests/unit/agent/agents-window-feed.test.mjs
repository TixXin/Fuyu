import assert from "node:assert/strict";
import { after, test } from "node:test";
import { createAgentSourceRegistry } from "../../../src/desktop/ui/features/agent-status/host/sources.mjs";
import { announceAgentsChanged, watchWindowAgentsFeed } from "../../../src/desktop/ui/features/agent-status/plugin/agentFeed.ts";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await sleep(10);
  }
  return check();
}

const ENTRY = { key: "claudeCode:a1", provider: "claudeCode", sessionId: "a1", title: "Fix the build", cwd: "/work", phase: "running", light: "working", updatedAt: 5, remoteHost: null, listed: true, unseen: false, turnStartedAt: 1 };

test("window agents feed coalesces bursts, ignores updatedAt-only ticks, and serializes slow async sources without out-of-order summaries", async () => {
  const sources = createAgentSourceRegistry();
  let base = { sessions: [ENTRY], others: [] };
  let calls = 0;
  sources.register({
    provider: "slowext",
    sessions: async () => {
      calls += 1;
      if (calls === 1) {
        await sleep(70);
        return [{ sessionId: "e1", phase: "running", light: "working", updatedAt: 1 }];
      }
      return [{ sessionId: "e1", phase: "waiting", light: "needs", updatedAt: 2 }];
    },
  });
  const heard = [];
  const watcher = watchWindowAgentsFeed({ getBase: () => base, sources, emit: (event) => heard.push(event), settleMs: 25 });
  cleanup.push(() => watcher.stop());

  announceAgentsChanged(base);
  await sleep(35);
  base = { sessions: [{ ...ENTRY, phase: "failed", light: "failed" }], others: [] };
  announceAgentsChanged(base);
  assert.ok(await until(() => heard.length === 2 || (calls >= 2 && heard.at(-1)?.failed === 1), 600));
  await sleep(80);
  assert.deepEqual(heard.at(-1), { count: 2, running: 0, waiting: 1, failed: 1 });

  const settledCount = heard.length;
  base = { sessions: [{ ...base.sessions[0], updatedAt: 9_999 }], others: [] };
  announceAgentsChanged(base);
  await sleep(80);
  assert.equal(heard.length, settledCount);
});
