import assert from "node:assert/strict";
import { test } from "node:test";
import { checkAction, HIGH_RISK_SERVICES } from "../../../packages/plugin-market/src/actions/index.mjs";
import { commandPreviews, confirmReason, typedPreviews } from "../../../src/desktop/ui/features/actions/host/gate.mjs";
import { httpRequest } from "../../../src/desktop/ui/features/actions/host/http.mjs";
import { runSteps } from "../../../src/desktop/ui/features/actions/host/runner.mjs";
import { createSteps } from "../../../src/desktop/ui/features/actions/host/steps.mjs";
import { inferItemPayload } from "../../../src/desktop/ui/features/search/command-view/viewModel.ts";

function makeHarness({ callService, intents, commands } = {}) {
  const serviceCalls = [];
  const intentCalls = [];
  const commandCalls = [];
  const steps = createSteps({
    services: {
      clipboard: { copyText: async () => ({ ok: true }), pasteText: async () => ({ ok: true }) },
      todos: { add: async () => ({ id: "t1" }), setNote: async () => ({}) },
      translator: { rewrite: async (p) => ({ text: p.text }) },
      ai: { status: async () => ({ ready: true, local: true }) },
      commands: {
        run: async (params) => {
          commandCalls.push(params);
          return commands ? commands(params) : { echoed: params.args };
        },
      },
      intents: intents ?? {
        find: async (params) => {
          intentCalls.push({ op: "find", params });
          return { targets: [{ plugin: "@bob/notes", command: "save", mode: "run" }] };
        },
        dispatch: async (params) => {
          intentCalls.push({ op: "dispatch", params });
          return { ok: true, mode: "run", output: { saved: true, received: params.payload } };
        },
      },
    },
    callService: async (service, method, params, options) => {
      serviceCalls.push({ service, method, params, options });
      return callService ? callService(service, method, params) : { ok: true, service, method, params };
    },
    fetch: async () => new Response(JSON.stringify({ items: [{ id: 1, title: "Alpha", urgent: true }] })),
    http: httpRequest,
    openUrl: async () => undefined,
    runProgram: async () => "ran",
  });
  return { steps, serviceCalls, intentCalls, commandCalls };
}

const runDoc = (doc, steps, extra = {}) =>
  runSteps({
    doc,
    steps,
    signal: new AbortController().signal,
    deadline: performance.now() + 60_000,
    now: new Date(2026, 11, 13, 12, 0),
    ...extra,
  });

test("v2 passes structured TypedValue losslessly across steps while preserving string templates", async () => {
  const { steps, serviceCalls, commandCalls } = makeHarness({
    callService: (_service, _method, params) => ({ count: params.records.length, first: params.records[0].title }),
  });
  const doc = {
    format: 2,
    id: "local/abcd1234",
    title: "Structured pipeline",
    accepts: { input: "json" },
    steps: [
      { id: "fetched", type: "http", method: "GET", url: "https://api.example.com/items", pick: "items" },
      { id: "cmd", type: "command", plugin: "@alice/proc", command: "enrich", args: { rows: "{{steps.fetched}}" } },
      { id: "svc", type: "service", service: "alice.notes/v1", method: "batch", params: { records: "{{steps.fetched}}", note: "from {{input}}" } },
      { type: "show", text: "count={{prev}}" },
    ],
  };
  assert.equal(checkAction(doc).ok, true);
  const result = await runDoc(doc, steps, { input: { type: "json", data: { origin: "clip" }, text: "clip" }, confirmed: true });
  assert.equal(result.state, "done", JSON.stringify(result.error));
  assert.deepEqual(commandCalls[0].args.rows, [{ id: 1, title: "Alpha", urgent: true }]);
  assert.deepEqual(serviceCalls[0].params.records, [{ id: 1, title: "Alpha", urgent: true }]);
  assert.equal(serviceCalls[0].params.note, "from clip");
  assert.deepEqual(result.outputValue, { kind: "json", text: '{"count":1,"first":"Alpha"}', value: { count: 1, first: "Alpha" } });
});

test("v2 branch step evaluates contains, equals, matches, kind, exists and notEmpty", async () => {
  const { steps } = makeHarness();
  const doc = {
    format: 2,
    id: "local/brch1234",
    title: "Branch test",
    accepts: { input: "image" },
    steps: [
      {
        id: "route",
        type: "branch",
        when: { from: "input", kind: "image", exists: true, notEmpty: true },
        then: [
          {
            type: "branch",
            when: { from: "input", matches: "\\.png$", contains: "shot" },
            then: [{ type: "transform", op: "template", text: "png-shot" }],
            else: [{ type: "transform", op: "template", text: "other-image" }],
          },
        ],
        else: [{ type: "transform", op: "template", text: "not-image" }],
      },
      {
        type: "branch",
        when: { from: "steps.route", equals: "png-shot" },
        then: [{ type: "transform", op: "upper", text: "{{steps.route}}" }],
      },
    ],
  };
  assert.equal(checkAction(doc).ok, true);
  const res1 = await runDoc(doc, steps, { input: { type: "image", path: "/tmp/shot-1.png" } });
  assert.equal(res1.state, "done");
  assert.equal(res1.output, "PNG-SHOT");

  const res2 = await runDoc(doc, steps, { input: { type: "image", path: "/tmp/photo.jpg" } });
  assert.equal(res2.state, "done");
  assert.equal(res2.output, "other-image");
});

test("v2 service step blocks high-risk services without confirmation and flags high risk in summary", async () => {
  assert.ok(HIGH_RISK_SERVICES.includes("secrets/v1"));
  assert.ok(HIGH_RISK_SERVICES.includes("accounts/v1"));
  assert.ok(HIGH_RISK_SERVICES.includes("input/v1"));

  const doc = {
    format: 2,
    id: "local/risk1234",
    title: "High risk service",
    accepts: { input: "none" },
    steps: [{ type: "service", service: "secrets/v1", method: "list" }],
  };
  const checked = checkAction(doc);
  assert.equal(checked.ok, true);
  assert.equal(checked.summary.risk, "high");
  assert.deepEqual(checked.summary.services, ["secrets/v1"]);
  assert.equal(confirmReason(checked.summary, null), "first");

  const { steps, serviceCalls } = makeHarness();
  const denied = await runDoc(doc, steps, { confirmed: false });
  assert.equal(denied.state, "failed");
  assert.equal(denied.error.code, "needs-confirm");
  assert.equal(serviceCalls.length, 0);

  const allowed = await runDoc(doc, steps, { confirmed: true });
  assert.equal(allowed.state, "done");
  assert.equal(serviceCalls.length, 1);
});

test("v2 intent step auto-discovers or targets a compatible plugin with TypedPayload", async () => {
  const { steps, intentCalls } = makeHarness();
  const doc = {
    format: 2,
    id: "local/intt1234",
    title: "Intent dispatch",
    accepts: { input: "text" },
    steps: [
      { type: "intent", payloadType: "text/markdown", text: "# {{input}}" },
    ],
  };
  assert.equal(checkAction(doc).ok, true);
  const res = await runDoc(doc, steps, { input: "hello", confirmed: true });
  assert.equal(res.state, "done");
  assert.equal(intentCalls[0].op, "find");
  assert.deepEqual(intentCalls[0].params, { accepts: "text/markdown" });
  assert.equal(intentCalls[1].op, "dispatch");
  assert.deepEqual(intentCalls[1].params, {
    plugin: "@bob/notes",
    command: "save",
    payload: { type: "text/markdown", text: "# hello" },
  });
});

test("inferItemPayload resolves explicit payload, openUrl, copy, detail markdown, or title", () => {
  const explicit = {
    type: "list",
    sections: [{ items: [{ id: "1", title: "A", payload: { type: "json/task", data: { id: 1 } } }] }],
  };
  assert.deepEqual(
    inferItemPayload(explicit, { kind: "list", section: null, item: explicit.sections[0].items[0] }, "en"),
    { type: "json/task", data: { id: 1 } },
  );

  const urlItem = {
    type: "list",
    sections: [{ items: [{ id: "2", title: "Link", actions: [{ id: "open", title: "Open", openUrl: "https://fuyu.tix.xin" }] }] }],
  };
  assert.deepEqual(
    inferItemPayload(urlItem, { kind: "list", section: null, item: urlItem.sections[0].items[0] }, "en"),
    { type: "url", url: "https://fuyu.tix.xin", text: "https://fuyu.tix.xin" },
  );

  const copyItem = {
    type: "list",
    sections: [{ items: [{ id: "3", title: "Row", actions: [{ id: "c", title: "Copy", copy: "copied text" }] }] }],
  };
  assert.deepEqual(
    inferItemPayload(copyItem, { kind: "list", section: null, item: copyItem.sections[0].items[0] }, "en"),
    { type: "text/plain", text: "copied text" },
  );

  const detail = { type: "detail", markdown: "# Heading" };
  assert.deepEqual(inferItemPayload(detail, null, "en"), { type: "text/markdown", text: "# Heading" });
});

test("a confirmation shows a file, an image or JSON the way the step receives it", () => {
  const doc = { steps: [{ type: "run", program: "open", args: ["{{input}}"] }, { type: "paste", text: "Got {{input}}" }] };
  const file = { input: { type: "file", path: "C:/a/report.pdf" }, params: {} };
  assert.match(commandPreviews(doc, file)[0], /C:\/a\/report\.pdf/);
  assert.deepEqual(typedPreviews(doc, file), ["Got C:/a/report.pdf"]);
  assert.deepEqual(typedPreviews(doc, { input: { count: 2 }, params: {} }), ['Got {"count":2}']);
});
