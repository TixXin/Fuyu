import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import * as root from "../src/index.mjs";
import * as actions from "../src/actions/index.mjs";
import { localAction, marketAction, withSteps } from "./actionFixtures.mjs";

const { checkAction, commandLine } = actions;
const summary = (doc) => {
  const result = checkAction(doc);
  assert.deepEqual(result.errors, []);
  return result.summary;
};
const zh = (doc) => summary(doc).sentences.map((sentence) => sentence["zh-CN"]);
const en = (doc) => summary(doc).sentences.map((sentence) => sentence.en);

test("the risk is the highest of the steps: none, low, medium, high", () => {
  const risk = (steps) => summary(withSteps(steps)).risk;
  assert.equal(risk([{ type: "transform", op: "upper", text: "{{input}}" }, { type: "show", text: "{{prev}}" }, { type: "copy", text: "{{prev}}" }]), "none");
  for (const step of [{ type: "paste", text: "x" }, { type: "openUrl", url: "https://a.com/" }, { type: "todo", title: "x" }, { type: "note", append: "x" }]) {
    assert.equal(risk([{ type: "copy", text: "x" }, step]), "low", step.type);
  }
  for (const step of [{ type: "http", method: "GET", url: "https://a.com/" }, { type: "ai", task: "polish", text: "x" }, { type: "command", plugin: "todos", command: "add" }]) {
    assert.equal(risk([{ type: "paste", text: "x" }, step]), "medium", step.type);
  }
  assert.equal(risk([{ type: "run", program: "git", args: ["pull"] }, { type: "show", text: "{{prev}}" }]), "high");
});

test("the summary lists domains, plugins, AI, command lines and secret names", () => {
  const doc = withSteps([
    { type: "http", method: "GET", url: "https://api.github.com/search?q={{input | url}}", headers: { Authorization: "token {{secret.github}}" } },
    { type: "openUrl", url: "https://GitHub.com/{{prev}}" },
    { type: "openUrl", url: "mailto:{{input}}" },
    { type: "http", method: "GET", url: "https://api.github.com/user" },
    { type: "ai", task: "summarize", text: "{{input}}" },
    { type: "command", plugin: "@someone/weather", command: "show" },
    { type: "command", plugin: "todos", command: "add" },
    { type: "run", program: "git", args: ["commit", "-m", "{{input}}"], cwd: "/repo" },
  ]);
  const result = summary(doc);
  assert.deepEqual(result.domains, ["api.github.com", "github.com"]);
  assert.deepEqual(result.plugins, ["@someone/weather", "todos"]);
  assert.equal(result.ai, true);
  assert.deepEqual(result.commands, [{ program: "git", args: ["commit", "-m", "{{input}}"], cwd: "/repo", line: "git commit -m {{input}}" }]);
  assert.deepEqual(result.secrets, ["github"]);
  assert.equal(result.risk, "high");
  assert.equal(result.kind, "local");
});

test("a command line quotes the arguments that need it", () => {
  assert.equal(commandLine("git", ["pull"]), "git pull");
  assert.equal(commandLine("C:\\Program Files\\Code\\code.exe", ["--goto", "a b", "", 'say "hi"', "C:\\x"]), '"C:\\Program Files\\Code\\code.exe" --goto "a b" "" "say \\"hi\\"" C:\\x');
});

test("the sentences say what happens to your text, in both languages", () => {
  const doc = marketAction();
  assert.deepEqual(zh(doc), ["会把你的文字交给 AI（用翻译设置里选的模型，可能在云端）", "会加一条待办"]);
  assert.deepEqual(en(doc), ["Gives your text to AI (the model chosen in Translation settings, which may be in the cloud)", "Adds a to-do"]);
});

test("sending your text, or only connecting, reads differently", () => {
  const send = withSteps([{ type: "http", method: "GET", url: "https://api.github.com/search?q={{input | url}}" }]);
  assert.deepEqual(zh(send), ["会把你的文字发给 api.github.com"]);
  const connect = withSteps([{ type: "http", method: "GET", url: "https://api.example.com/rates" }]);
  assert.deepEqual(en(connect), ["Connects to api.example.com"]);
  const viaSteps = withSteps([
    { id: "t", type: "transform", op: "trim", text: "{{input}}" },
    { type: "copy", text: "x" },
    { type: "openUrl", url: "https://github.com/search?q={{prev | url}}" },
    { type: "http", method: "POST", url: "https://a.com/", json: { q: "{{steps.t}}" } },
  ]);
  assert.deepEqual(zh(viaSteps), ["会把结果复制到剪贴板", "会把你的文字放进网址，用浏览器打开 github.com", "会把你的文字发给 a.com"]);
  const fromParams = withSteps([{ type: "http", method: "GET", url: "https://a.com/?q={{params.q}}" }], { params: [{ id: "q", label: "Q", type: "text" }] });
  assert.deepEqual(zh(fromParams), ["会把你的文字发给 a.com"]);
});

test("each kind of step has its sentence, and repeats are listed once", () => {
  const doc = withSteps([
    { type: "paste", text: "{{input}}", enter: true },
    { type: "note", append: "{{input}}" },
    { type: "openUrl", url: "mailto:{{input}}" },
    { type: "http", method: "POST", url: "https://a.com/", headers: { "X-Key": "{{secret.key}}" } },
    { type: "command", plugin: "todos", command: "add", args: { title: "{{input}}" } },
    { type: "command", plugin: "todos", command: "add", args: { title: "{{input}}" } },
    { type: "run", program: "git", args: ["pull"] },
  ]);
  assert.deepEqual(zh(doc), [
    "会把文字粘贴到当前窗口并按回车",
    "会在今天的笔记里追加文字",
    "会打开邮件程序写一封新邮件",
    "会连接 a.com",
    "会把你存的密钥「key」发给 a.com",
    "会把你的文字交给插件 todos 的命令 add",
    "会在你的电脑上运行：git pull",
  ]);
});

test("an action that only reworks text says so", () => {
  const doc = withSteps([{ type: "transform", op: "json-format", text: "{{input}}" }, { type: "show", text: "{{prev}}" }]);
  assert.deepEqual(zh(doc), ["只在本机处理文字、显示结果，不连网，也不改动别的东西"]);
});

test("there is no summary for an action that fails the check", () => {
  const result = checkAction(localAction({ steps: [{ type: "run", program: "{{input}}", args: [] }] }));
  assert.equal(result.ok, false);
  assert.equal(result.summary, null);
});

test("the island and the market CI get the very same functions from either entry", () => {
  for (const name of ["checkAction", "checkActionText", "summarizeAction", "parseTemplate", "renderTemplate", "urlTarget"]) {
    assert.equal(typeof actions[name], "function", name);
    assert.equal(root[name], actions[name], name);
  }
});

test("the action checks import nothing from Node, so the island's webview can bundle them", () => {
  const start = fileURLToPath(new URL("../src/actions/index.mjs", import.meta.url));
  const seen = new Set();
  const strays = [];
  const visit = (file) => {
    if (seen.has(file)) return;
    seen.add(file);
    const text = readFileSync(file, "utf8");
    for (const [, specifier] of text.matchAll(/(?:from|import)\s*\(?\s*["']([^"']+)["']/g)) {
      if (specifier.startsWith(".")) visit(join(dirname(file), specifier));
      else strays.push(`${relative(dirname(start), file)}: ${specifier}`);
    }
  };
  visit(start);
  assert.deepEqual(strays, []);
  assert.ok(seen.size > 5);
});
