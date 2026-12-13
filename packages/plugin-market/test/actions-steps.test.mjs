import assert from "node:assert/strict";
import { test } from "node:test";
import { STEP_TYPES, checkAction } from "../src/actions/index.mjs";
import { stepErrors, warningPaths, withSteps } from "./actionFixtures.mjs";

const valid = {
  transform: [
    { type: "transform", op: "upper", text: "{{steps.src}}" },
    { type: "transform", op: "replace", text: "{{input}}", pattern: "\\s+", replacement: "-", ignoreCase: true },
    { type: "transform", op: "extract", text: "{{input}}", pattern: "#(\\d+)", group: 1 },
    { type: "transform", op: "json-get", text: "{{input}}", path: "data.items.0.name" },
    { type: "transform", op: "timestamp-to-date", text: "{{input}}", unit: "ms" },
    { type: "transform", op: "date-to-timestamp", text: "{{input}}", unit: "s" },
    { type: "transform", op: "template", text: "{{params.lang}}: {{input | trim | truncate:80}}" },
  ],
  show: [{ type: "show", text: "{{prev}}" }, { type: "show", text: { "zh-CN": "好了：{{prev}}", en: "Done: {{prev}}" }, actions: ["copy", "todo"] }],
  copy: [{ type: "copy", text: "{{steps.src}}" }],
  paste: [{ type: "paste", text: "{{prev}}", enter: true }],
  openUrl: [
    { type: "openUrl", url: "https://github.com/search?q={{input | url}}" },
    { type: "openUrl", url: "https://www.bing.com/search?q={{input|url}}#top" },
    { type: "openUrl", url: "mailto:{{input}}" },
    { type: "openUrl", url: "https://example.com" },
  ],
  todo: [{ type: "todo", title: "{{input | first-line}}" }, { type: "todo", title: "x", date: "2026-12-01", project: "work", note: "{{input}}" }, { type: "todo", title: "x", date: "{{today}}" }],
  note: [{ type: "note", append: "{{now}} {{input}}" }],
  http: [
    { type: "http", method: "GET", url: "https://api.github.com/search/repositories?q={{input | url}}", pick: "items.0.full_name", timeoutMs: 30000 },
    { type: "http", method: "POST", url: "https://api.example.com/v1/", headers: { Authorization: "Bearer {{secret.token}}" }, json: { text: "{{input}}", key: "{{secret.token}}", n: 1, tags: ["a", "{{params.lang}}"] } },
    { type: "http", method: "PUT", url: "http://localhost:8080/items/{{input | url}}", body: "{{input}}" },
  ],
  ai: [{ type: "ai", task: "translate", text: "{{input}}" }, { type: "ai", prompt: "Explain in {{params.lang}}", text: "{{steps.src}}" }],
  command: [
    { type: "command", plugin: "todos", command: "add" },
    { type: "command", plugin: "@someone/weather", command: "show.city", args: { city: "{{input}}", days: 3 } },
  ],
  run: [
    { type: "run", program: "git", args: ["pull"], cwd: "/Users/me/site" },
    { type: "run", program: "C:\\Tools\\open.exe", args: ["--path", "{{input}}"], stdin: "{{prev}}", timeoutMs: 60000 },
  ],
  branch: [
    { type: "branch", when: { contains: "err" }, then: [{ type: "show", text: "failed" }], else: [{ type: "copy", text: "{{prev}}" }] },
    { type: "branch", when: { from: "steps.src", kind: "json", notEmpty: true }, then: [{ type: "copy", text: "{{steps.src}}" }] },
  ],
  service: [
    { type: "service", service: "todos/v1", method: "list", params: { limit: 10 }, pick: "items" },
    { type: "service", service: "alice.notes/v1", method: "save", inputFrom: "prev", timeoutMs: 5000 },
  ],
  intent: [
    { type: "intent", payloadType: "text/markdown", text: "{{prev}}", plugin: "@bob/notes", command: "save" },
    { type: "intent", inputFrom: "prev" },
  ],
};

const invalid = {
  transform: [
    [{ type: "transform", op: "reverse", text: "{{input}}" }, ["steps[1].op"]],
    [{ type: "transform", op: "trim" }, ["steps[1].text"]],
    [{ type: "transform", op: "replace", text: "x", pattern: "(", replacement: "" }, ["steps[1].pattern"]],
    [{ type: "transform", op: "replace", text: "x", pattern: "a", ignoreCase: "yes" }, ["steps[1].ignoreCase", "steps[1].replacement"]],
    [{ type: "transform", op: "extract", text: "x", pattern: "#(\\d+)", group: 2 }, ["steps[1].group"]],
    [{ type: "transform", op: "json-get", text: "x", path: "a..b" }, ["steps[1].path"]],
    [{ type: "transform", op: "timestamp-to-date", text: "x", unit: "min" }, ["steps[1].unit"]],
    [{ type: "transform", op: "date-to-timestamp", text: "x", unit: "auto" }, ["steps[1].unit"]],
  ],
  show: [
    [{ type: "show" }, ["steps[1].text"]],
    [{ type: "show", text: { en: "only english" } }, ["steps[1].text"]],
    [{ type: "show", text: "x", actions: ["copy", "copy"] }, ["steps[1].actions"]],
    [{ type: "show", text: "x", actions: ["share"] }, ["steps[1].actions"]],
  ],
  copy: [[{ type: "copy", text: 42 }, ["steps[1].text"]]],
  paste: [[{ type: "paste", text: "x", enter: "yes" }, ["steps[1].enter"]]],
  openUrl: [
    [{ type: "openUrl", url: "{{input}}" }, ["steps[1].url"]],
    [{ type: "openUrl", url: "https://{{input}}.example.com/" }, ["steps[1].url"]],
    [{ type: "openUrl", url: "https://example.com{{input}}" }, ["steps[1].url"]],
    [{ type: "openUrl", url: "javascript:alert(1)" }, ["steps[1].url"]],
    [{ type: "openUrl", url: "file:///etc/passwd" }, ["steps[1].url"]],
    [{ type: "openUrl", url: "https://user@example.com/" }, ["steps[1].url"]],
    [{ type: "openUrl", url: "https://example.com\\{{input}}" }, ["steps[1].url"]],
    [{ type: "openUrl", url: "HTTPS://example.com/" }, ["steps[1].url"]],
  ],
  todo: [
    [{ type: "todo" }, ["steps[1].title"]],
    [{ type: "todo", title: "x", date: "tomorrow" }, ["steps[1].date"]],
  ],
  note: [[{ type: "note", text: "x" }, ["steps[1].append"]]],
  http: [
    [{ type: "http", method: "FETCH", url: "https://a.com/" }, ["steps[1].method"]],
    [{ type: "http", method: "GET", url: "ftp://a.com/" }, ["steps[1].url"]],
    [{ type: "http", method: "GET", url: "mailto:me@a.com" }, ["steps[1].url"]],
    [{ type: "http", method: "GET", url: "https://{{params.host}}/x" }, ["steps[1].url", "steps[1].url"]],
    [{ type: "http", method: "GET", url: "https://a.com/", body: "x" }, ["steps[1].body"]],
    [{ type: "http", method: "POST", url: "https://a.com/", body: "x", json: {} }, ["steps[1].json"]],
    [{ type: "http", method: "POST", url: "https://a.com/", headers: { Host: "evil.com" } }, ["steps[1].headers.Host"]],
    [{ type: "http", method: "POST", url: "https://a.com/", headers: { "Bad Name": "x" } }, ["steps[1].headers.Bad Name"]],
    [{ type: "http", method: "POST", url: "https://a.com/", headers: { "X-A": "a\r\nHost: b" } }, ["steps[1].headers.X-A"]],
    [{ type: "http", method: "POST", url: "https://a.com/", json: { "{{input}}": 1 } }, ["steps[1].json.{{input}}"]],
    [{ type: "http", method: "GET", url: "https://a.com/", pick: "" }, ["steps[1].pick"]],
    [{ type: "http", method: "GET", url: "https://a.com/", timeoutMs: 30001 }, ["steps[1].timeoutMs"]],
  ],
  ai: [
    [{ type: "ai", text: "{{input}}" }, ["steps[1].task"]],
    [{ type: "ai", task: "summarize", prompt: "x", text: "{{input}}" }, ["steps[1].task"]],
    [{ type: "ai", task: "explain", text: "{{input}}" }, ["steps[1].task"]],
    [{ type: "ai", prompt: "  ", text: "{{input}}" }, ["steps[1].prompt"]],
    [{ type: "ai", task: "polish" }, ["steps[1].text"]],
  ],
  command: [
    [{ type: "command", plugin: "Weather!", command: "x" }, ["steps[1].plugin"]],
    [{ type: "command", plugin: "{{input}}", command: "x" }, ["steps[1].plugin"]],
    [{ type: "command", plugin: "todos", command: "{{input}}" }, ["steps[1].command"]],
    [{ type: "command", plugin: "actions", command: "run" }, ["steps[1].plugin"]],
    [{ type: "command", plugin: "todos", command: "add", args: { title: "{{secret.key}}" } }, ["steps[1].args.title"]],
  ],
  run: [
    [{ type: "run", program: "{{input}}", args: [] }, ["steps[1].program"]],
    [{ type: "run", program: "git {{input}}", args: [] }, ["steps[1].program"]],
    [{ type: "run", program: "git", args: "pull {{input}}" }, ["steps[1].args"]],
    [{ type: "run", program: "git" }, ["steps[1].args"]],
    [{ type: "run", program: "git", args: [1] }, ["steps[1].args[0]"]],
    [{ type: "run", program: "git", args: [], cwd: "{{input}}" }, ["steps[1].cwd"]],
    [{ type: "run", program: "git", args: [], timeoutMs: 60001 }, ["steps[1].timeoutMs"]],
    [{ type: "run", program: "", args: [] }, ["steps[1].program"]],
  ],
  branch: [
    [{ type: "branch", when: {}, then: [{ type: "show", text: "x" }] }, ["steps[1].when"]],
    [{ type: "branch", when: { contains: "a" }, then: [] }, ["steps[1].then"]],
    [{ type: "branch", when: { kind: "video/mp4" }, then: [{ type: "show", text: "x" }] }, ["steps[1].when.kind"]],
    [{ type: "branch", when: { from: "steps.missing", exists: true }, then: [{ type: "show", text: "x" }] }, ["steps[1].when.from"]],
    [
      {
        type: "branch",
        when: { notEmpty: true },
        then: [
          {
            type: "branch",
            when: { notEmpty: true },
            then: [
              {
                type: "branch",
                when: { notEmpty: true },
                then: [{ type: "branch", when: { notEmpty: true }, then: [{ type: "show", text: "too deep" }] }],
              },
            ],
          },
        ],
      },
      ["steps[1].then[0].then[0].then[0]"],
    ],
  ],
  service: [
    [{ type: "service", service: "NotAService", method: "list" }, ["steps[1].service"]],
    [{ type: "service", service: "todos/v1", method: "BadMethod" }, ["steps[1].method"]],
    [{ type: "service", service: "{{input}}", method: "list" }, ["steps[1].service"]],
    [{ type: "service", service: "todos/v1", method: "list", inputFrom: "steps.nope" }, ["steps[1].inputFrom"]],
    [{ type: "service", service: "todos/v1", method: "list", timeoutMs: 30001 }, ["steps[1].timeoutMs"]],
  ],
  intent: [
    [{ type: "intent" }, ["steps[1].payloadType"]],
    [{ type: "intent", payloadType: "video/mp4" }, ["steps[1].payloadType"]],
    [{ type: "intent", payloadType: "text/plain", plugin: "actions", command: "run" }, ["steps[1].plugin"]],
    [{ type: "intent", payloadType: "text/plain", plugin: "@bob/notes" }, ["steps[1].command"]],
    [{ type: "intent", payloadType: "files", paths: [] }, ["steps[1].paths"]],
  ],
};

const lang = { params: [{ id: "lang", label: "Language", type: "select", options: ["en", "ja"] }] };

test("every step type has valid and invalid examples here", () => {
  assert.deepEqual(Object.keys(valid).sort(), [...STEP_TYPES].sort());
  assert.deepEqual(Object.keys(invalid).sort(), [...STEP_TYPES].sort());
  assert.equal(STEP_TYPES.length, 14);
});

for (const type of STEP_TYPES) {
  test(`a well-formed ${type} step passes`, () => {
    for (const step of valid[type]) assert.deepEqual(stepErrors(step, lang), [], JSON.stringify(step));
  });

  test(`a malformed ${type} step is rejected at the field that is wrong`, () => {
    for (const [step, paths] of invalid[type]) assert.deepEqual(stepErrors(step, lang), paths, JSON.stringify(step));
  });
}

test("an unknown step type, or a step that is not an object, is an error", () => {
  assert.deepEqual(stepErrors({ type: "eval", code: "1" }), ["steps[1].type"]);
  assert.deepEqual(stepErrors("copy"), ["steps[1]"]);
});

test("a field a step does not know is a warning, not an error", () => {
  const doc = withSteps([{ type: "copy", text: "{{input}}", color: "red" }, { type: "transform", op: "trim", text: "x", pattern: "a" }]);
  assert.equal(checkAction(doc).ok, true);
  assert.deepEqual(warningPaths(doc), ["steps[0].color", "steps[1].pattern"]);
});

test("step ids are names and are used once", () => {
  const twice = withSteps([
    { id: "a", type: "transform", op: "trim", text: "x" },
    { id: "a", type: "transform", op: "trim", text: "y" },
  ]);
  assert.deepEqual(checkAction(twice).errors.map((problem) => problem.path), ["steps[1].id"]);
  assert.deepEqual(stepErrors({ id: "has space", type: "copy", text: "x" }), ["steps[1].id"]);
  assert.deepEqual(stepErrors({ id: "constructor", type: "copy", text: "x" }), []);
});

test("an action has 1 to 20 steps", () => {
  const copy = { type: "copy", text: "x" };
  assert.deepEqual(checkAction(withSteps([])).errors.map((problem) => problem.path), ["steps"]);
  assert.equal(checkAction(withSteps(new Array(20).fill(copy))).ok, true);
  assert.deepEqual(checkAction(withSteps(new Array(21).fill(copy))).errors.map((problem) => problem.path), ["steps"]);
});
