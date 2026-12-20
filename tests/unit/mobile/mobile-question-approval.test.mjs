import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import {
  BIOMETRIC_GRACE_MS,
  createBiometricGrace,
  needsBiometricCheck,
  wrapDecideWithBiometric,
} from "../../../src/mobile/src/ui/approvals/biometricGate.ts";
import {
  answeredQuestionCount,
  answerForQuestion,
  buildQuestionAnswers,
  buildQuestionViewModel,
  EMPTY_QUESTION_PICK,
  questionGate,
  readQuestions,
  setQuestionCustomText,
  toggleQuestionOption,
} from "../../../src/mobile/src/ui/approvals/questionModel.ts";
import { approvalErrorKey, buildDecideRequest } from "../../../src/mobile/src/ui/approvals/sessionAllow.ts";
import { inlineApprovals } from "../../../src/mobile/src/ui/home/sessionGroups.ts";

const SINGLE_Q = {
  question: "路由怎么迁？",
  header: "路由方案",
  multiSelect: false,
  allowCustom: true,
  options: [
    { label: "保留旧路由", description: "兼容旧链接" },
    { label: "全部迁移", description: "切到新结构" },
  ],
};

const MULTI_Q = {
  question: "需要跑哪些检查？",
  header: "检查项",
  multiSelect: true,
  allowCustom: false,
  options: [
    { label: "类型检查" },
    { label: "单元测试" },
    { label: "打包构建" },
  ],
};

const CUSTOM_ONLY_Q = {
  question: "还有补充要求吗？",
  multiSelect: false,
  allowCustom: true,
  options: [],
};

test("readQuestions accepts valid normalized questions and rejects legacy, empty, duplicate or unanswerable payloads", () => {
  const parsed = readQuestions([SINGLE_Q, MULTI_Q, CUSTOM_ONLY_Q]);
  assert.equal(parsed?.length, 3);
  assert.equal(parsed[0].header, "路由方案");
  assert.equal(parsed[1].allowCustom, false);
  assert.deepEqual(parsed[2].options, []);

  for (const invalid of [
    undefined,
    null,
    [],
    "not-array",
    [{ question: "   ", multiSelect: false, allowCustom: true, options: [] }],
    [{ question: "No bool", options: [] }],
    [{ question: "No options and no custom", multiSelect: false, allowCustom: false, options: [] }],
    [
      { question: "Dup?", multiSelect: false, allowCustom: true, options: [] },
      { question: "Dup?", multiSelect: false, allowCustom: true, options: [] },
    ],
  ]) {
    assert.equal(readQuestions(invalid), null);
  }
});

test("buildQuestionViewModel marks invisible characters in headers, questions and options while preserving raw answer values", () => {
  const sneakyLabel = "继续\u200b执行\u202e";
  const model = buildQuestionViewModel([
    {
      question: "确认操作\u2028隐藏行",
      header: "危险\u200b提示",
      multiSelect: false,
      allowCustom: false,
      options: [{ label: sneakyLabel, description: "含不可见字符\u200c说明" }],
    },
  ]);
  assert.equal(model.invisible, true);
  assert.equal(model.truncated, false);
  assert.equal(model.questions[0].rawQuestion, "确认操作\u2028隐藏行");
  assert.equal(model.questions[0].options[0].rawLabel, sneakyLabel);
  assert.doesNotMatch(model.questions[0].question, /\u2028/);
  assert.doesNotMatch(model.questions[0].options[0].label, /[\u200b\u202e]/);
  assert.match(model.questions[0].options[0].label, /U\+200B/);
  assert.match(model.questions[0].options[0].description, /U\+200C/);
  assert.equal(questionGate(model, { expanded: false, fit: true }), "expand");
  assert.equal(questionGate(model, { expanded: true, fit: true }), "approve");
});

test("questionGate enforces read-full-before-answer and blocks truncated payloads", () => {
  const clean = buildQuestionViewModel([SINGLE_Q]);
  assert.equal(clean.invisible, false);
  assert.equal(clean.truncated, false);
  assert.equal(questionGate(clean, { expanded: false, fit: false }), "expand");
  assert.equal(questionGate(clean, { expanded: true, fit: false }), "approve");
  assert.equal(questionGate(clean, { expanded: false, fit: true }), "approve");

  const truncated = buildQuestionViewModel([SINGLE_Q], { toolInput: { truncated: true } });
  assert.equal(truncated.truncated, true);
  assert.equal(questionGate(truncated, { expanded: true, fit: true }), "computer");
});

test("single-select, multi-select, custom text and multi-question picks build exact desktop answers", () => {
  const p1 = toggleQuestionOption(EMPTY_QUESTION_PICK, SINGLE_Q, "保留旧路由");
  assert.equal(answerForQuestion(SINGLE_Q, p1), "保留旧路由");

  const p1Custom = setQuestionCustomText(SINGLE_Q, "先迁一半，保留重定向");
  assert.deepEqual(p1Custom.labels, []);
  assert.equal(answerForQuestion(SINGLE_Q, p1Custom), "先迁一半，保留重定向");

  let p2 = toggleQuestionOption(EMPTY_QUESTION_PICK, MULTI_Q, "打包构建");
  p2 = toggleQuestionOption(p2, MULTI_Q, "类型检查");
  assert.equal(answerForQuestion(MULTI_Q, p2), "类型检查, 打包构建");
  assert.deepEqual(setQuestionCustomText(MULTI_Q, "ignored"), EMPTY_QUESTION_PICK);

  const p3 = setQuestionCustomText(CUSTOM_ONLY_Q, "不要改锁文件");
  assert.equal(answeredQuestionCount([SINGLE_Q, MULTI_Q, CUSTOM_ONLY_Q], [p1Custom, p2, EMPTY_QUESTION_PICK]), 2);
  assert.equal(buildQuestionAnswers([SINGLE_Q, MULTI_Q, CUSTOM_ONLY_Q], [p1Custom, p2, EMPTY_QUESTION_PICK]), null);
  assert.deepEqual(buildQuestionAnswers([SINGLE_Q, MULTI_Q, CUSTOM_ONLY_Q], [p1Custom, p2, p3]), {
    "路由怎么迁？": "先迁一半，保留重定向",
    "需要跑哪些检查？": "类型检查, 打包构建",
    "还有补充要求吗？": "不要改锁文件",
  });
});

test("buildDecideRequest and approvalErrorKey validate question answers and map errors in zh and en", () => {
  const item = { id: 9, questions: [SINGLE_Q, MULTI_Q] };
  assert.deepEqual(
    buildDecideRequest(item, "answer", { answers: { "路由怎么迁？": "保留旧路由", "需要跑哪些检查？": "单元测试, 类型检查" } }),
    {
      ok: true,
      payload: {
        id: 9,
        decision: "answer",
        answers: { "路由怎么迁？": "保留旧路由", "需要跑哪些检查？": "类型检查, 单元测试" },
      },
    },
  );
  assert.deepEqual(buildDecideRequest(item, "answer", { answers: { "路由怎么迁？": "保留旧路由" } }), {
    ok: false,
    errorKey: "questionAnswerIncomplete",
  });
  assert.deepEqual(
    buildDecideRequest(item, "answer", { answers: { "路由怎么迁？": "保留旧路由", "需要跑哪些检查？": "随便写" } }),
    { ok: false, errorKey: "questionAnswerIncomplete" },
  );
  assert.deepEqual(buildDecideRequest({ id: 9 }, "answer", { answers: { "路由怎么迁？": "保留旧路由" } }), {
    ok: false,
    errorKey: "approvalAnswerOnComputer",
  });
  assert.deepEqual(buildDecideRequest(undefined, "answer", { answers: { "路由怎么迁？": "保留旧路由" } }), {
    ok: false,
    errorKey: "questionExpired",
  });

  for (const [code, expected] of [
    ["NOT_PERMITTED", "questionNotGranted"],
    ["PERMISSION_DENIED", "questionNotGranted"],
    ["UNSUPPORTED_KIND", "approvalAnswerOnComputer"],
    ["ALREADY_DECIDED", "questionAlreadyAnswered"],
    ["NOT_FOUND", "questionExpired"],
  ]) {
    const key = approvalErrorKey(code, "answer");
    assert.equal(key, expected);
    assert.ok(zh[key], `zh missing ${key}`);
    assert.ok(en[key], `en missing ${key}`);
  }
});

test("answering a question requires biometric verification just like approving", async () => {
  assert.equal(needsBiometricCheck("answer"), true);
  let prompted = 0;
  const sent = [];
  const grace = createBiometricGrace(BIOMETRIC_GRACE_MS, () => 1000);
  const decide = wrapDecideWithBiometric({
    decide: async (item, decision, opts) => {
      sent.push([item.key, decision, opts?.answers]);
    },
    isEnabled: () => true,
    isDemo: () => false,
    isGraceValid: () => grace.isValid(),
    markVerified: () => grace.markVerified(),
    authenticate: async () => {
      prompted += 1;
      return prompted === 2;
    },
    isStillCurrent: () => true,
  });

  const target = { key: "d:9", desktopId: "d", id: 9 };
  await decide(target, "answer", { answers: { "路由怎么迁？": "保留旧路由" } });
  assert.equal(sent.length, 0);
  await decide(target, "answer", { answers: { "路由怎么迁？": "保留旧路由" } });
  assert.equal(prompted, 2);
  assert.deepEqual(sent, [["d:9", "answer", { "路由怎么迁？": "保留旧路由" }]]);
});

test("inlineApprovals includes structured answerable questions and skips legacy questions", () => {
  const inline = inlineApprovals([
    { id: 1, sessionId: "s-new", kind: "question", canDecide: true, receivedAt: 10, questions: [SINGLE_Q] },
    { id: 2, sessionId: "s-old", kind: "question", canDecide: false, receivedAt: 10 },
    { id: 3, sessionId: "s-unparsed", kind: "question", canDecide: true, receivedAt: 10 },
  ]);
  assert.equal(inline.get("s-new")?.item.id, 1);
  assert.equal(inline.has("s-old"), false);
  assert.equal(inline.has("s-unparsed"), false);
});
