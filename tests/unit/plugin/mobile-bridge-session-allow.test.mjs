import assert from "node:assert/strict";
import test from "node:test";
import {
  arrivedApprovalForPhone,
  decideApprovalForPhone,
  listApprovalsForPhone,
} from "../../../plugins/v3/official/mobile-bridge/src/approvalScope.ts";
import { createHandlers, forwardEvents, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";

const SAMPLE_SCOPE = {
  id: "rule:Bash(npm test:*)",
  kind: "commandPrefix",
  summary: {
    "zh-CN": "本会话里所有 npm test 开头的命令",
    en: "Commands starting with npm test in this session",
  },
  rule: "Bash(npm test:*)",
};

const SAMPLE_ITEM = {
  id: 12,
  kind: "permission",
  agent: "claudeCode",
  sessionId: "s1",
  cwd: "/repo",
  toolName: "Bash",
  toolInput: { command: "npm test -- watch" },
  receivedAt: 1000,
  canDecide: true,
  sessionAllow: SAMPLE_SCOPE,
};

function mockApprovals({ grant = "allow-and-deny", items = [SAMPLE_ITEM], onDecide } = {}) {
  const listeners = new Map();
  const calls = [];
  return {
    calls,
    emit: (event, data) => {
      for (const fn of listeners.get(event) ?? []) fn(data);
    },
    client: {
      list: async () => ({ approvals: items.map((item) => ({ ...item })), at: 2000 }),
      permission: grant === null ? undefined : async () => ({ readDeclared: true, decideDeclared: true, decideGrant: grant }),
      decide: async (params) => {
        calls.push(params);
        if (onDecide) return onDecide(params);
        return { accepted: true, id: params.id, decision: params.decision };
      },
      on: (event, fn) => {
        listeners.set(event, [...(listeners.get(event) ?? []), fn]);
        return () => undefined;
      },
    },
  };
}

test("mobile-bridge hides sessionAllow on older Fuyu or when the desktop grant is only allow-and-deny or deny-only", async () => {
  for (const grant of [null, "none", "deny-only", "allow-and-deny"]) {
    const { client } = mockApprovals({ grant });
    const listed = await listApprovalsForPhone(client);
    assert.equal("sessionAllow" in listed.approvals[0], false, `grant=${grant} must strip sessionAllow from list`);
    const arrived = await arrivedApprovalForPhone(client, { approval: SAMPLE_ITEM, at: 2100 });
    assert.equal("sessionAllow" in arrived.approval, false, `grant=${grant} must strip sessionAllow from arrived`);
  }

  const upgraded = mockApprovals({ grant: "allow-session-and-deny" });
  const listed = await listApprovalsForPhone(upgraded.client);
  assert.deepEqual(listed.approvals[0].sessionAllow, SAMPLE_SCOPE);
  const arrived = await arrivedApprovalForPhone(upgraded.client, { approval: SAMPLE_ITEM, at: 2100 });
  assert.deepEqual(arrived.approval.sessionAllow, SAMPLE_SCOPE);
});

test("mobile-bridge rejects allowSession when sessionAllowId is missing, mismatched or not granted, and forwards when matched", async () => {
  const lowGrant = mockApprovals({
    grant: "allow-and-deny",
    onDecide: () => {
      throw Object.assign(new Error("only allow and deny"), { code: "not-permitted" });
    },
  });
  await assert.rejects(
    decideApprovalForPhone(lowGrant.client, { id: 12, decision: "allowSession", sessionAllowId: SAMPLE_SCOPE.id }),
    { code: "NOT_PERMITTED" },
  );

  const oldDesktop = mockApprovals({
    grant: "allow-and-deny",
    onDecide: () => {
      throw Object.assign(new Error('approvals/v1 decide only accepts "allow" or "deny"'), { code: "bad-params" });
    },
  });
  await assert.rejects(
    decideApprovalForPhone(oldDesktop.client, { id: 12, decision: "allowSession", sessionAllowId: SAMPLE_SCOPE.id }),
    { code: "NOT_PERMITTED" },
  );

  const fullGrant = mockApprovals({ grant: "allow-session-and-deny" });
  await assert.rejects(
    decideApprovalForPhone(fullGrant.client, { id: 12, decision: "allowSession" }),
    { code: "BAD_PARAMS" },
  );
  await assert.rejects(
    decideApprovalForPhone(fullGrant.client, { id: 12, decision: "allow", sessionAllowId: SAMPLE_SCOPE.id }),
    { code: "BAD_PARAMS" },
  );
  await assert.rejects(
    decideApprovalForPhone(fullGrant.client, { id: 12, decision: "allowSession", sessionAllowId: "rule:Bash(git push:*)" }),
    { code: "SCOPE_MISMATCH" },
  );
  await assert.rejects(
    decideApprovalForPhone(fullGrant.client, { id: 999, decision: "allowSession", sessionAllowId: SAMPLE_SCOPE.id }),
    { code: "NOT_FOUND" },
  );
  assert.equal(fullGrant.calls.length, 0, "mismatched scope must be rejected before deciding");

  const ok = await decideApprovalForPhone(fullGrant.client, {
    id: 12,
    decision: "allowSession",
    sessionAllowId: SAMPLE_SCOPE.id,
  });
  assert.deepEqual(ok, { accepted: true, id: 12, decision: "allowSession" });
  assert.deepEqual(fullGrant.calls, [{ id: 12, decision: "allowSession", sessionAllowId: SAMPLE_SCOPE.id }]);

  const raceMismatch = mockApprovals({
    grant: "allow-session-and-deny",
    onDecide: () => {
      throw Object.assign(new Error("request changed in kernel"), { code: "scope-mismatch" });
    },
  });
  await assert.rejects(
    decideApprovalForPhone(raceMismatch.client, { id: 12, decision: "allowSession", sessionAllowId: SAMPLE_SCOPE.id }),
    { code: "SCOPE_MISMATCH" },
  );
});

test("createHandlers and forwardEvents wire filtered approvals.list, approvals.arrived and approvals.decide", async () => {
  let grant = "allow-and-deny";
  const mock = mockApprovals({ grant: "allow-and-deny" });
  mock.client.permission = async () => ({ readDeclared: true, decideDeclared: true, decideGrant: grant });
  const noop = { on: () => () => undefined };
  const services = {
    agents: { sessions: async () => ({ sessions: [], others: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({}), toolOutput: async () => ({}), subscribe: async () => ({}), unsubscribe: async () => ({}), on: () => () => undefined },
    control: { capabilities: async () => ({}), sendPrompt: async () => ({}), interrupt: async () => ({}) },
    approvals: mock.client,
    todos: { list: async () => ({}), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    system: noop,
    appearance: { get: async () => ({}), on: () => () => undefined },
  };
  const fanout = new TranscriptFanout(services);
  const handlers = createHandlers(services, fanout, () => DEFAULT_CONFIG, () => "Desk");
  const emitted = [];
  forwardEvents(services, { emit: async (name, data) => void emitted.push([name, data]) }, fanout);

  const before = await handlers["approvals.list"]({}, {});
  assert.equal("sessionAllow" in before.approvals[0], false);
  mock.emit("approvals.arrived", { approval: SAMPLE_ITEM, at: 1 });
  mock.emit("arrived", { approval: SAMPLE_ITEM, at: 1 });
  await new Promise((resolve) => setImmediate(resolve));
  const arrivedBefore = emitted.find(([name]) => name === "approvals.arrived");
  assert.equal("sessionAllow" in arrivedBefore[1].approval, false);

  emitted.length = 0;
  grant = "allow-session-and-deny";
  const after = await handlers["approvals.list"]({}, {});
  assert.deepEqual(after.approvals[0].sessionAllow, SAMPLE_SCOPE);
  mock.emit("arrived", { approval: SAMPLE_ITEM, at: 2 });
  await new Promise((resolve) => setImmediate(resolve));
  const arrivedAfter = emitted.find(([name]) => name === "approvals.arrived");
  assert.deepEqual(arrivedAfter[1].approval.sessionAllow, SAMPLE_SCOPE);

  const decided = await handlers["approvals.decide"]({ id: 12, decision: "allowSession", sessionAllowId: SAMPLE_SCOPE.id }, {});
  assert.deepEqual(decided, { accepted: true, id: 12, decision: "allowSession" });
});
