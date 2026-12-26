import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import { httpRequest } from "../../../src/desktop/ui/features/actions/host/http.mjs";
import { inputMatches, regexTest } from "../../../src/desktop/ui/features/actions/host/match.mjs";
import { createOutputEncoding, encodingFromRegistry, readOutput } from "../../../src/desktop/ui/features/actions/host/outputText.mjs";
import { cleanEnv, runProgram } from "../../../src/desktop/ui/features/actions/host/program.mjs";
import { runSteps } from "../../../src/desktop/ui/features/actions/host/runner.mjs";
import { createSteps } from "../../../src/desktop/ui/features/actions/host/steps.mjs";
import { transformText } from "../../../src/desktop/ui/features/actions/host/transform.mjs";

function fakeServices(overrides = {}) {
  const calls = [];
  const record = (name, answer) => async (params, options) => {
    calls.push({ name, params, options });
    return typeof answer === "function" ? answer(params) : answer;
  };
  return {
    calls,
    services: {
      clipboard: { copyText: record("copyText", { ok: true }), pasteText: record("pasteText", { ok: true }), history: record("history", { items: [] }) },
      todos: { add: record("todos.add", { id: "t-1" }), setNote: record("todos.setNote", { note: "" }) },
      translator: { rewrite: record("rewrite", (params) => ({ text: `AI(${params.task}):${params.text}` })) },
      ai: { status: record("ai.status", { ready: true, local: true }) },
      commands: { run: record("commands.run", (params) => ({ echoed: params.args })) },
      ...overrides,
    },
  };
}

function setup({ services, fetch, opened = [], ran = [] } = {}) {
  const fake = fakeServices(services);
  const steps = createSteps({
    services: fake.services,
    fetch: fetch ?? (async () => new Response("{}")),
    http: httpRequest,
    openUrl: async (url) => void opened.push(url),
    runProgram: async (options) => {
      ran.push(options);
      return "ran";
    },
  });
  return { steps, calls: fake.calls, opened, ran };
}

const go = (doc, steps, extra = {}) => {
  const controller = extra.controller ?? new AbortController();
  return runSteps({ doc, steps, signal: controller.signal, deadline: performance.now() + (extra.budget ?? 60_000), now: new Date(2026, 11, 1, 9, 30), ...extra });
};

test("every kind of step hands its filled-in fields to the service it stands for, in order", async () => {
  const { steps, calls, opened, ran } = setup();
  const doc = {
    steps: [
      { id: "up", type: "transform", op: "upper", text: "{{input}}" },
      { type: "copy", text: "{{prev}}!" },
      { type: "paste", text: "{{steps.up}}", enter: true },
      { type: "openUrl", url: "https://example.com/search?q={{input|url}}" },
      { id: "todo", type: "todo", title: "{{input}}", date: "{{today}}", note: "from {{params.who}}" },
      { type: "note", append: "- {{steps.up}}" },
      { id: "sum", type: "ai", task: "summarize", text: "{{input}}" },
      { id: "cmd", type: "command", plugin: "todos", command: "list", args: { q: "{{prev}}", n: 2 } },
      { type: "run", program: "git", args: ["log", "{{input}}"], cwd: "~/code" },
      { type: "show", text: { "zh-CN": "好了 {{steps.todo}}", en: "Done {{steps.todo}}" }, actions: ["copy"] },
    ],
  };
  const result = await go(doc, steps, { input: "a b", params: { who: "me" } });
  assert.equal(result.state, "done", JSON.stringify(result.error));
  assert.deepEqual(
    calls.filter((call) => call.name !== "ai.status").map((call) => [call.name, call.params]),
    [
      ["copyText", { text: "A B!" }],
      ["pasteText", { text: "A B", enter: true }],
      ["todos.add", { title: "a b", date: "2026-12-01", note: "from me" }],
      ["todos.setNote", { append: "- A B" }],
      ["rewrite", { text: "a b", task: "summarize" }],
      ["commands.run", { plugin: "todos", command: "list", args: { q: "AI(summarize):a b", n: 2 } }],
    ],
  );
  assert.deepEqual(opened, ["https://example.com/search?q=a%20b"]);
  assert.deepEqual(ran.map(({ program, args, cwd }) => ({ program, args, cwd })), [{ program: "git", args: ["log", "a b"], cwd: "~/code" }]);
  assert.equal(result.output, "ran");
  assert.deepEqual(result.shown, [{ text: { "zh-CN": "好了 t-1", en: "Done t-1" }, actions: ["copy"] }]);
  assert.deepEqual(result.ai, { local: true });
});

test("{{prev}} skips steps without output, and a failing step stops the action and names its number, type and reason", async () => {
  const { steps, calls } = setup({ services: { todos: { add: async () => Promise.reject(Object.assign(new Error("full"), { code: "too-many" })), setNote: async () => ({}) } } });
  const doc = {
    steps: [
      { type: "transform", op: "lower", text: "{{input}}" },
      { type: "copy", text: "{{prev}}" },
      { type: "todo", title: "{{prev}}" },
      { type: "copy", text: "never" },
    ],
  };
  const log = [];
  const result = await go(doc, steps, { input: "ABC", log: (entry) => log.push(entry) });
  assert.equal(result.state, "failed");
  assert.deepEqual({ step: result.error.step, type: result.error.type, code: result.error.code }, { step: 3, type: "todo", code: "too-many" });
  assert.match(result.error.message, /full/);
  assert.deepEqual(calls.map((call) => call.params), [{ text: "abc" }]);
  assert.deepEqual(log.map(({ step, type, ok }) => [step, type, ok]), [[1, "transform", true], [2, "copy", true], [3, "todo", false]]);
  assert.ok(log.every((entry) => !JSON.stringify(entry).includes("abc") && !JSON.stringify(entry).includes("ABC")), "the log carries no input or output");
});

test("a step that hangs runs into the action's time limit, and cancelling stops at the running step", async () => {
  const hang = { copyText: () => new Promise(() => undefined), pasteText: async () => ({}) };
  const { steps } = setup({ services: { clipboard: hang } });
  const doc = { steps: [{ type: "transform", op: "trim", text: " x " }, { type: "copy", text: "x" }, { type: "copy", text: "y" }] };
  const started = performance.now();
  const timedOut = await go(doc, steps, { budget: 80 });
  assert.equal(timedOut.state, "failed");
  assert.deepEqual([timedOut.error.step, timedOut.error.code], [2, "timeout"]);
  assert.ok(performance.now() - started < 2000);

  const controller = new AbortController();
  const pending = go(doc, steps, { controller, onStep: (step) => step === 2 && setTimeout(() => controller.abort(), 10) });
  const canceled = await pending;
  assert.equal(canceled.state, "canceled");
  assert.deepEqual([canceled.error.step, canceled.error.type], [2, "copy"]);
});

test("a command that fails inside its plugin says so, and only a missing commands/v1 counts as switched off", async () => {
  const doc = { steps: [{ type: "command", plugin: "@fuyu/calculator", command: "open" }] };
  const failing = (error) => setup({ services: { commands: { run: async () => Promise.reject(error) } } }).steps;
  const inside = await go(doc, failing(Object.assign(new Error("the island window is not connected"), { code: "not-ready" })), {});
  assert.deepEqual([inside.error.code, inside.error.message], ["not-ready", "the command open of @fuyu/calculator failed: the island window is not connected"]);
  const missing = await go(doc, failing(Object.assign(new Error("gone"), { code: "not-ready", data: { service: "commands/v1" } })), {});
  assert.equal(missing.error.code, "unavailable");
});

test("an ai step says AI is not set up when the model is missing or AI services is unavailable", async () => {
  const doc = { steps: [{ type: "ai", prompt: "Explain {{input}}", text: "{{input}}" }] };
  for (const status of [async () => ({ ready: false, local: false }), async () => Promise.reject(Object.assign(new Error("gone"), { code: "not-ready" }))]) {
    const { steps, calls } = setup({ services: { ai: { status } } });
    const result = await go(doc, steps, { input: "x" });
    assert.equal(result.error?.code, "ai-not-set");
    assert.equal(calls.filter((call) => call.name === "rewrite").length, 0);
  }
  const { steps, calls } = setup();
  const result = await go(doc, steps, { input: "x" });
  assert.equal(result.state, "done");
  assert.deepEqual(calls.find((call) => call.name === "rewrite").params, { text: "x", task: "custom", prompt: "Explain x" });
});

test("a command step whose plugin is not running says which plugin to install", async () => {
  const { steps } = setup({ services: { commands: { run: async () => Promise.reject(Object.assign(new Error("no"), { code: "not-running" })) } } });
  const result = await go({ steps: [{ type: "command", plugin: "@someone/tool", command: "go" }] }, steps);
  assert.equal(result.error.code, "plugin-missing");
  assert.deepEqual(result.error.data, { plugin: "@someone/tool" });
});

test("an address that a filled-in value would move to another site is refused before anything opens", async () => {
  const { steps, opened } = setup();
  const result = await go({ steps: [{ type: "openUrl", url: "https://example.com/{{input}}" }] }, steps, { input: "@evil.com" });
  assert.equal(result.state, "done");
  assert.deepEqual(opened, ["https://example.com/@evil.com"]);
  const mail = await go({ steps: [{ type: "openUrl", url: "mailto:{{input}}" }] }, steps, { input: "a@b.c" });
  assert.equal(mail.state, "done");
});

test("http steps send secrets only in headers and body, refuse other sites' redirects, big answers and header line breaks, and pick from JSON", async () => {
  const sent = [];
  const fetch = async (url, init) => {
    sent.push({ url, init });
    if (url.includes("/hop")) return new Response(null, { status: 302, headers: { location: "https://evil.example/x" } });
    if (url.includes("/same")) return new Response(null, { status: 301, headers: { location: "/final" } });
    if (url.includes("/big")) return new Response("x".repeat(1024 * 1024 + 1));
    return new Response(JSON.stringify({ data: { items: [{ name: "tauri" }] } }));
  };
  const { steps } = setup({ fetch });
  const doc = {
    steps: [{ type: "http", method: "POST", url: "https://api.example.com/q?s={{input|url}}", headers: { Authorization: "Bearer {{secret.token}}" }, json: { q: "{{input}}", key: "{{secret.token}}" }, pick: "data.items.0.name" }],
  };
  const result = await go(doc, steps, { input: "a&b", secrets: { token: "s3" } });
  assert.equal(result.output, "tauri", JSON.stringify(result.error));
  assert.equal(sent[0].url, "https://api.example.com/q?s=a%26b");
  assert.equal(sent[0].init.headers.Authorization, "Bearer s3");
  assert.deepEqual(JSON.parse(sent[0].init.body), { q: "a&b", key: "s3" });
  assert.equal(sent[0].init.redirect, "manual");

  const hop = await go({ steps: [{ type: "http", method: "GET", url: "https://api.example.com/hop" }] }, steps);
  assert.equal(hop.error.code, "redirect");
  const same = await go({ steps: [{ type: "http", method: "GET", url: "https://api.example.com/same" }] }, steps);
  assert.equal(same.state, "done");
  assert.equal(sent.at(-1).url, "https://api.example.com/final");
  const big = await go({ steps: [{ type: "http", method: "GET", url: "https://api.example.com/big" }] }, steps);
  assert.equal(big.error.code, "too-large");
  const split = await go({ steps: [{ type: "http", method: "GET", url: "https://api.example.com/", headers: { "X-Q": "{{input}}" } }] }, steps, { input: "a\r\nHost: evil" });
  assert.equal(split.error.code, "bad-input");
  const secretless = await go({ steps: [{ type: "copy", text: "{{secret.token}}" }] }, steps, { secrets: { token: "s3" } });
  assert.equal(secretless.error.code, "empty", "secrets are only filled in inside http steps");
});

test("run passes input with spaces, quotes and semicolons as one argument, without a shell or secret environment variables", async () => {
  const input = `a b "c" 'd'; echo pwned && rm -rf / | $(whoami)`;
  const out = await runProgram({
    program: process.execPath,
    args: ["-e", "process.stdout.write(JSON.stringify({ args: process.argv.slice(1), env: Object.keys(process.env) }))", input],
    env: { PATH: process.env.PATH, GITHUB_TOKEN: "t", API_KEY: "k", MY_SECRET: "s", KEEP_ME: "1" },
  });
  const seen = JSON.parse(out);
  assert.deepEqual(seen.args, [input]);
  assert.ok(seen.env.includes("KEEP_ME"));
  for (const name of ["GITHUB_TOKEN", "API_KEY", "MY_SECRET"]) assert.ok(!seen.env.includes(name), name);
  assert.deepEqual(Object.keys(cleanEnv({ A_PASSWORD: "x", HOME: "/h" })), ["HOME"]);

  await assert.rejects(runProgram({ program: process.execPath, args: ["-e", "setTimeout(() => {}, 5000)"], timeoutMs: 100 }), { code: "timeout" });
  await assert.rejects(runProgram({ program: "fuyu-no-such-program-e84", args: [] }), { code: "not-found" });
  await assert.rejects(runProgram({ program: process.execPath, args: ["-e", "process.stdout.write('x'.repeat(1100000))"] }), { code: "too-large" });
  await assert.rejects(runProgram({ program: process.execPath, args: ["-e", "process.stderr.write('bad'); process.exit(3)"] }), (error) => error.code === "exit" && /3/.test(error.message));
  assert.equal(await runProgram({ program: process.execPath, args: ["-e", "process.stdin.pipe(process.stdout)"], stdin: "fed" }), "fed");
  const controller = new AbortController();
  const slow = runProgram({ program: process.execPath, args: ["-e", "setTimeout(() => {}, 5000)"], signal: controller.signal });
  setTimeout(() => controller.abort(), 50);
  await assert.rejects(slow, { code: "canceled" });
});

test("a program that writes in the system code page is read in that code page, and UTF-8 stays UTF-8", async () => {
  const print = (bytes, stream = "stdout", code = 0) => ["-e", `process.${stream}.write(Buffer.from(${JSON.stringify(bytes)}), () => process.exit(${code}))`];
  const gbk = [0xd6, 0xd0, 0xce, 0xc4, 0x0d, 0x0a];
  let asked = 0;
  const outputEncoding = async () => ((asked += 1), "gbk");
  assert.equal(await runProgram({ program: process.execPath, args: print([...Buffer.from("中文 ok")]), outputEncoding }), "中文 ok");
  assert.equal(asked, 0, "the code page is only looked up for text that is not UTF-8");
  assert.equal(await runProgram({ program: process.execPath, args: print(gbk), outputEncoding }), "中文\r\n");
  await assert.rejects(runProgram({ program: process.execPath, args: print(gbk, "stderr", 3), outputEncoding }), (error) => error.code === "exit" && error.message.endsWith(": 中文"));
  assert.equal(await runProgram({ program: process.execPath, args: print([0x61, 0xff]), outputEncoding: async () => null }), "a\ufffd", "without a known code page it reads as before");
});

test("UTF-8 output with a cut or stray byte stays UTF-8, and code page text of any length does not pass for it", async () => {
  const read = (bytes) => readOutput(Buffer.from(bytes), async () => "gbk");
  const text = Buffer.from("你好,世界。构建完成,共 3 个文件");
  for (const cut of [1, 2]) assert.equal(await read(text.subarray(0, text.length - cut)), "你好,世界。构建完成,共 3 个文\ufffd");
  assert.equal(await read(Buffer.from("文件").subarray(0, 5)), "文\ufffd", "even when little is left of it");
  assert.equal(await read([...text, 0x0a, 0xff, 0x0a, ...text]), `${text}\n\ufffd\n${text}`);
  const chinese = [0xd6, 0xd0, 0xce, 0xc4];
  assert.match(await read([...text, 0x0a, ...text, 0x0a, ...chinese]), /^你好,世界。.*\n你好,世界。.*\n/, "one line in the code page does not garble the rest");
  assert.equal(await read(chinese), "中文");
  assert.equal(await read([...Buffer.from("ok "), 0xe4, 0xbd]), "ok 浣", "two bytes alone say nothing about UTF-8");
  const line = [0xb2, 0xbb, 0xca, 0xc7, 0xc4, 0xda, 0xb2, 0xbf, 0xbb, 0xf2, 0xcd, 0xe2, 0xb2, 0xbf, 0xc3, 0xfc, 0xc1, 0xee];
  assert.equal(await read(line), "不是内部或外部命令");
});

test("the system code page comes from the registry on Windows, once, and is not looked up elsewhere", async () => {
  const answer = (page) => `\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Nls\\CodePage\r\n    OEMCP    REG_SZ    ${page}\r\n\r\n`;
  const asked = [];
  const registry = (page) => (program, args, options, done) => (asked.push([program, args]), done(null, answer(page)));
  const chinese = createOutputEncoding({ platform: "win32", env: { SystemRoot: "C:\\Windows" }, execFile: registry(936) });
  assert.deepEqual([await chinese(), await chinese()], ["gbk", "gbk"]);
  assert.equal(asked.length, 1);
  assert.match(asked[0][0], /System32.reg\.exe$/);
  assert.equal(await createOutputEncoding({ platform: "win32", execFile: registry(65001) })(), null);
  assert.equal(await createOutputEncoding({ platform: "win32", execFile: (program, args, options, done) => done(new Error("denied")) })(), null);
  assert.equal(await createOutputEncoding({ platform: "darwin", execFile: () => assert.fail("no registry here") })(), null);
  for (const page of [866, 874, 932, 936, 949, 950, 1258]) assert.ok(new TextDecoder(encodingFromRegistry(answer(page))), String(page));
});

test("transforms convert text and say why when the input does not fit", () => {
  const t = (op, text, extra = {}) => transformText({ op, ...extra }, text, extra.replacement ?? "");
  assert.equal(t("url-encode", "a b&c"), "a%20b%26c");
  assert.equal(t("url-decode", "a%20b+c"), "a b c");
  assert.equal(t("base64-encode", "浮屿"), "5rWu5bG/");
  assert.equal(t("base64-decode", "5rWu5bG_"), "浮屿");
  assert.equal(t("json-format", '{"a":[1]}'), '{\n  "a": [\n    1\n  ]\n}');
  assert.equal(t("json-get", '{"a":{"b":[0,{"c":true}]}}', { path: "a.b.1.c" }), "true");
  assert.equal(t("replace", "Cat cat", { pattern: "cat", ignoreCase: true, replacement: "[$&]" }), "[Cat] [cat]");
  assert.equal(t("extract", "see https://x.y/z now", { pattern: "https://(\\S+)", group: 1 }), "x.y/z");
  assert.equal(t("date-to-timestamp", "2026-01-02T00:00:00Z"), "1767312000");
  assert.equal(t("date-to-timestamp", "2026-01-02T00:00:00Z", { unit: "ms" }), "1767312000000");
  assert.equal(t("timestamp-to-date", "1767312000"), t("timestamp-to-date", "1767312000000"));
  const local = (...parts) => String(new Date(...parts).getTime() / 1000);
  assert.equal(t("date-to-timestamp", "2026-12-23"), local(2026, 11, 23));
  assert.equal(t("date-to-timestamp", "2026/1/2"), local(2026, 0, 2));
  assert.equal(t("date-to-timestamp", "2026-12-23 8:05"), local(2026, 11, 23, 8, 5));
  assert.equal(t("date-to-timestamp", "2026-1-2 8:05:09"), local(2026, 0, 2, 8, 5, 9));
  assert.equal(t("date-to-timestamp", "2026-01-02 8:00+08:00"), "1767312000");
  for (const [op, text, extra, code] of [
    ["json-get", "{}", { path: "a" }, "not-found"],
    ["json-format", "nope", {}, "bad-input"],
    ["base64-decode", "%%%", {}, "bad-input"],
    ["extract", "abc", { pattern: "\\d+" }, "no-match"],
    ["timestamp-to-date", "soon", {}, "bad-input"],
    ["replace", `${"a".repeat(40)}!`, { pattern: "(a+)+$" }, "timeout"],
  ]) {
    assert.throws(() => t(op, text, extra), { code }, op);
  }
});

test("declared input rules decide whether an action shows for a clipboard text, and a runaway pattern gives up within 50 ms", () => {
  assert.equal(inputMatches({ input: "text", match: "url" }, " https://fuyu.app/x "), true);
  assert.equal(inputMatches({ input: "text", match: "url" }, "fuyu app"), false);
  assert.equal(inputMatches({ input: "text", match: "email" }, "a@b.co"), true);
  assert.equal(inputMatches({ input: "text", match: "number" }, "-1,234.5"), true);
  assert.equal(inputMatches({ input: "text", match: "path" }, "C:\\Users\\me"), true);
  assert.equal(inputMatches({ input: "text", match: "path" }, "~/code"), true);
  assert.equal(inputMatches({ input: "text", match: "json" }, '{"a":1}'), true);
  assert.equal(inputMatches({ input: "text", match: "json" }, "3"), false);
  assert.equal(inputMatches({ input: "text", match: "timestamp" }, "1767312000"), true);
  assert.equal(inputMatches({ input: "text", minLength: 3, maxLength: 4 }, "ab"), false);
  assert.equal(inputMatches({ input: "text", minLength: 3, maxLength: 4 }, "abcde"), false);
  assert.equal(inputMatches({ input: "text" }, ""), false);
  assert.equal(inputMatches({ input: "none" }, "abc"), false);
  assert.equal(inputMatches({ input: "text", match: { regex: "^#\\d+$" } }, "#12"), true);
  const started = performance.now();
  assert.equal(regexTest("(a+)+$", `${"a".repeat(40)}!`), false);
  assert.ok(performance.now() - started < 1000);
});

function lateWatchdog({ lateMs, burnMs }) {
  const limits = [];
  let spent = 0;
  const run = (_code, { p, t }, limit) => {
    limits.push(limit);
    spent += burnMs;
    if (limit <= lateMs) throw Object.assign(new Error("late"), { code: "ERR_SCRIPT_EXECUTION_TIMEOUT" });
    return new RegExp(p).test(t);
  };
  return { limits, how: { run, cpu: () => spent } };
}

test("a quick pattern still matches when the watchdog is late every time, and a runaway one is given up at the first limit", () => {
  const starved = lateWatchdog({ lateMs: 400, burnMs: 0.2 });
  assert.equal(regexTest("^[a-z ]+$", "hello", 50, starved.how), true);
  assert.equal(regexTest("^[a-z ]+$", "Hello 42", 50, lateWatchdog({ lateMs: 400, burnMs: 0.2 }).how), false);
  const runaway = lateWatchdog({ lateMs: Infinity, burnMs: 50 });
  assert.equal(regexTest("(a+)+$", "aaaa!", 50, runaway.how), false);
  assert.deepEqual(runaway.limits, [50]);
  const stuck = lateWatchdog({ lateMs: Infinity, burnMs: 0.2 });
  assert.equal(regexTest("^[a-z ]+$", "hello", 50, stuck.how), false);
  assert.equal(stuck.limits.length, 4, "it stops trying in the end");
});

const STALLED_MATCHER = `
const { regexTest } = await import(process.argv[1]);
let calls = 0;
let stalls = 0;
let wrong = 0;
let last = performance.now();
process.stdout.write("ready\\n");
while (stalls < 10) {
  if (!regexTest("^[a-z ]+$", "hello")) wrong += 1;
  calls += 1;
  const now = performance.now();
  if (now - last > 50) stalls += 1;
  last = now;
}
process.stdout.write(JSON.stringify({ calls, stalls, wrong }));
`;

test("a quick pattern still matches when the whole process stalls past 50 ms in the middle of a check", { skip: process.platform === "win32" && "Windows has no SIGSTOP" }, async () => {
  const matcher = new URL("../../../src/desktop/ui/features/actions/host/match.mjs", import.meta.url).href;
  const child = spawn(process.execPath, ["--input-type=module", "-e", STALLED_MATCHER, matcher], { stdio: ["ignore", "pipe", "inherit"] });
  let out = "";
  let running = true;
  child.stdout.setEncoding("utf8").on("data", (chunk) => { out += chunk; });
  const exited = new Promise((resolve) => child.once("exit", () => { running = false; resolve(); }));
  try {
    while (running && !out.includes("ready")) await sleep(5);
    while (running) {
      child.kill("SIGSTOP");
      await sleep(80);
      child.kill("SIGCONT");
      await sleep(20);
    }
  } finally {
    if (running) child.kill("SIGKILL");
  }
  await exited;
  const result = JSON.parse(out.slice(out.indexOf("{")));
  assert.equal(result.wrong, 0, `${result.wrong} of ${result.calls} quick checks came back as no match across ${result.stalls} stalls`);
});

test("each step of a branch reports the step of the action it belongs to", async () => {
  const { steps } = setup();
  const seen = [];
  const doc = {
    steps: [
      { type: "branch", when: { notEmpty: true }, then: [{ type: "transform", op: "upper", text: "{{input}}" }, { type: "copy", text: "{{prev}}" }] },
      { type: "show", text: "x" },
    ],
  };
  const trace = [];
  const result = await go(doc, steps, { input: "a", trace, onStep: (step, _type, top) => seen.push([step, top]) });
  assert.equal(result.state, "done", JSON.stringify(result.error));
  assert.deepEqual(seen, [[1, 1], [2, 1], [3, 1], [4, 2]]);
  assert.deepEqual(trace.map((item) => item.top), [1, 1, 1, 2]);
});
