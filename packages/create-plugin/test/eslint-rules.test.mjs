import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import { Linter } from "eslint";
import tseslint from "typescript-eslint";
import fuyu from "@fuyu/plugin-cli/eslint";
import { ESLINT, generate, run } from "./helpers.mjs";

const review = await import(pathToFileURL(createRequire(import.meta.resolve("@fuyu/plugin-cli")).resolve("@fuyu/plugin-review")).href);
const CONFIG = [{ files: ["**/*.{ts,tsx}"], languageOptions: { parser: tseslint.parser } }, ...fuyu.configs.recommended];

function lint(code, filename = "src/plugin.tsx") {
  return new Linter().verify(code, CONFIG, { filename }).map((message) => ({ rule: message.ruleId, severity: message.severity, kind: /\(review:sensitive, ([\w-]+)\)$/.exec(message.message)?.[1] }));
}

const rulesIn = (code, filename) => lint(code, filename).map((message) => message.rule);

test("plugin code may not start timers, add listeners or inject styles that outlive the plugin", () => {
  const stopped = {
    "fuyu/no-unmanaged-timer": ["setTimeout(() => {}, 10);", "setInterval(tick, 1000);", "setImmediate(tick);", "window.setTimeout(tick);", 'globalThis["setInterval"](tick, 5);', "self.setImmediate(tick);"],
    "fuyu/no-unmanaged-listener": ['addEventListener("message", onMessage);', 'window.addEventListener("resize", onResize);', 'button.addEventListener("click", onClick);'],
    "fuyu/no-injected-style": ['document.createElement("style");', 'document.createElement("LINK");', "document.head.append(node);", "document.adoptedStyleSheets = [];", 'sheet.insertRule("a {}");', "new CSSStyleSheet();"],
  };
  for (const [rule, lines] of Object.entries(stopped)) {
    for (const line of lines) assert.deepEqual(lint(line), [{ rule, severity: 2, kind: undefined }], line);
  }
  const allowed = [
    "ctx.setTimeout(tick, 10); ctx.setInterval(tick, 1000); await ctx.sleep(5);",
    "function later(setTimeout: (run: () => void) => void) { setTimeout(tick); }",
    "let handle: ReturnType<typeof setTimeout> | undefined; clearTimeout(handle);",
    'ctx.host.on("timers", onTimers); const page = <button onClick={onClick} />;',
    'import "./styles.css"; document.createElement("div");',
  ];
  for (const code of allowed) assert.deepEqual(rulesIn(code), [], code);
});

test("tests run outside the plugin, so only the review warnings apply to them", () => {
  assert.deepEqual(rulesIn('await new Promise((done) => setTimeout(done, 10)); addEventListener("x", f);', "tests/host.test.ts"), []);
  assert.deepEqual(rulesIn("setTimeout(done, 10);", "src/clock.test.ts"), []);
  assert.deepEqual(rulesIn('eval("1");', "tests/host.test.ts"), ["fuyu/review-sensitive"]);
});

test("review-sensitive warns about exactly the calls the market review scan shows a maintainer", () => {
  const samples = [
    'import { spawn } from "node:child_process";',
    'export { runInNewContext } from "vm";',
    'const cp = require("child_process"); const fs = require("node:fs");',
    'const mod = await import("node:vm"); const local = await import("./local.ts");',
    "const loaded = await import(name); const required = require(name);",
    'eval("1 + 1"); (0, eval)("2"); window.eval(code);',
    'const f = new Function("a", "return a"); const g = Function("return 1");',
    'setTimeout("tick()", 10); setInterval(`tick(${n})`, 10); setTimeout("x" + y, 1); setTimeout(() => tick(), 10);',
    'process.binding("fs"); process.dlopen(module, file);',
    "os.homedir(); tmpdir(); os.userInfo();",
    'const home = process.env.HOME; const data = process.env["APPDATA"]; const config = process.env.XDG_CONFIG_HOME; const path = process.env.PATH;',
    "ctx.sleep(10); const total = items.reduce((sum, item) => sum + item.size, 0);",
  ];
  for (const code of samples) {
    const warned = lint(code, "src/host.ts").filter((message) => message.rule === "fuyu/review-sensitive");
    assert.ok(warned.every((message) => message.severity === 1), code);
    const scanned = review.scanCode(code).sensitive.map((item) => item.kind);
    assert.deepEqual(warned.map((message) => message.kind).sort(), scanned.sort(), code);
  }
});

test("npm run lint in a new project uses the shared rules and stops a bare setTimeout", () => {
  const { options } = generate({ name: "linted" });
  const dir = options.dir;
  const printed = run(dir, ESLINT, ["--print-config", "src/host.ts"]);
  assert.equal(printed.status, 0, printed.output);
  const rules = JSON.parse(printed.stdout).rules;
  assert.deepEqual(rules["fuyu/no-unmanaged-timer"], [2]);
  assert.deepEqual(rules["fuyu/review-sensitive"], [1]);

  writeFileSync(join(dir, "src", "leak.ts"), "export const leak = setTimeout(() => {}, 1000);\n");
  mkdirSync(join(dir, "tests"), { recursive: true });
  writeFileSync(join(dir, "tests", "wait.test.ts"), "export const wait = new Promise((done) => setTimeout(done, 10));\n");
  const lintRun = run(dir, ESLINT, ["."]);
  assert.equal(lintRun.status, 1, lintRun.output);
  assert.match(lintRun.output, /leak\.ts\s+1:21\s+error\s+Use ctx\.setTimeout.*fuyu\/no-unmanaged-timer/);
  assert.doesNotMatch(lintRun.output, /wait\.test\.ts/);
});
