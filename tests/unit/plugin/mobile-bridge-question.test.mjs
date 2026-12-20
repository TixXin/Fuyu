import assert from "node:assert/strict";
import test from "node:test";
import {
  arrivedApprovalForPhone,
  decideApprovalForPhone,
  listApprovalsForPhone,
} from "../../../plugins/v3/official/mobile-bridge/src/approvalScope.ts";
import { closedNotice } from "../../../plugins/v3/official/mobile-bridge/src/pushText.ts";

const STRUCTURED_QUESTION = {
  id: 21,
  kind: "question",
  agent: "claudeCode",
  sessionId: "s1",
  cwd: "/repo",
  toolName: "AskUserQuestion",
  toolInput: { questions: [{ question: "Which route?", header: "Route", multiSelect: false, options: [{ label: "Old" }] }] },
  receivedAt: 1000,
  canDecide: true,
  questions: [
    {
      question: "Which route?",
      header: "Route",
      multiSelect: false,
      allowCustom: true,
      options: [{ label: "Old", description: "Keep old" }],
    },
  ],
};

function mockApprovals({ items = [STRUCTURED_QUESTION], onDecide } = {}) {
  const calls = [];
  return {
    calls,
    client: {
      list: async () => ({ approvals: items.map((item) => ({ ...item })), at: 2000 }),
      permission: async () => ({ readDeclared: true, decideDeclared: true, decideGrant: "allow-and-deny" }),
      decide: async (params) => {
        calls.push(params);
        if (onDecide) return onDecide(params);
        return { accepted: true, id: params.id, decision: params.decision };
      },
    },
  };
}

test("mobile-bridge forwards normalized questions and downgrades legacy or malformed questions to non-decidable", async () => {
  const legacy = { ...STRUCTURED_QUESTION, id: 22, canDecide: false, questions: undefined };
  const malformed = { ...STRUCTURED_QUESTION, id: 23, canDecide: true, questions: [{ question: "Broken" }] };
  const { client } = mockApprovals({ items: [STRUCTURED_QUESTION, legacy, malformed] });

  const listed = await listApprovalsForPhone(client);
  assert.equal(listed.approvals[0].canDecide, true);
  assert.equal(listed.approvals[0].questions.length, 1);
  assert.equal(listed.approvals[1].canDecide, false);
  assert.equal("questions" in listed.approvals[1], false);
  assert.equal(listed.approvals[2].canDecide, false);
  assert.equal("questions" in listed.approvals[2], false);

  const arrived = await arrivedApprovalForPhone(client, { approval: STRUCTURED_QUESTION, at: 2100 });
  assert.equal(arrived.approval.canDecide, true);
  assert.equal(arrived.approval.questions.length, 1);
});

test("mobile-bridge validates answer params, forwards answers to approvals/v1, and maps permission errors", async () => {
  const mock = mockApprovals();
  await assert.rejects(decideApprovalForPhone(mock.client, { id: 21, decision: "answer" }), { code: "BAD_PARAMS" });
  await assert.rejects(decideApprovalForPhone(mock.client, { id: 21, decision: "answer", answers: {} }), { code: "BAD_PARAMS" });
  await assert.rejects(
    decideApprovalForPhone(mock.client, { id: 21, decision: "answer", answers: { "Which route?": "   " } }),
    { code: "BAD_PARAMS" },
  );
  await assert.rejects(
    decideApprovalForPhone(mock.client, { id: 21, decision: "answer", message: "hi", answers: { "Which route?": "Old" } }),
    { code: "BAD_PARAMS" },
  );
  await assert.rejects(
    decideApprovalForPhone(mock.client, { id: 21, decision: "allow", answers: { "Which route?": "Old" } }),
    { code: "BAD_PARAMS" },
  );
  assert.equal(mock.calls.length, 0);

  const ok = await decideApprovalForPhone(mock.client, {
    id: 21,
    decision: "answer",
    answers: { "Which route?": "Old" },
  });
  assert.deepEqual(ok, { accepted: true, id: 21, decision: "answer" });
  assert.deepEqual(mock.calls, [{ id: 21, decision: "answer", answers: { "Which route?": "Old" } }]);

  const denied = mockApprovals({
    onDecide: () => {
      throw Object.assign(new Error("deny-only"), { code: "not-permitted" });
    },
  });
  await assert.rejects(
    decideApprovalForPhone(denied.client, { id: 21, decision: "answer", answers: { "Which route?": "Old" } }),
    { code: "NOT_PERMITTED" },
  );

  assert.equal(closedNotice("answer", "zh").body, "已回答");
  assert.equal(closedNotice("answer", "en").body, "Answered");
});
