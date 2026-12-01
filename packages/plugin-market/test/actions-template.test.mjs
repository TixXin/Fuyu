import assert from "node:assert/strict";
import { test } from "node:test";
import { checkAction, parseTemplate, renderTemplate, renderValue, templateRefs, urlTarget } from "../src/actions/index.mjs";
import { errorPaths, localAction, messages, withSteps } from "./actionFixtures.mjs";

test("a template names one variable and a chain of the fixed filters", () => {
  assert.deepEqual(templateRefs("{{input}} {{ prev }} {{now}} {{today}} {{params.lang}} {{steps.sum}} {{secret.token}}"), [
    { kind: "input" },
    { kind: "prev" },
    { kind: "now" },
    { kind: "today" },
    { kind: "params", name: "lang" },
    { kind: "steps", name: "sum" },
    { kind: "secret", name: "token" },
  ]);
  const [part] = parseTemplate("{{ input | trim | lower | truncate:5 }}").parts;
  assert.deepEqual(part.filters, [{ name: "trim" }, { name: "lower" }, { name: "truncate", n: 5 }]);
  assert.deepEqual(parseTemplate("plain text } and }}").parts, ["plain text } and }}"]);
});

test("unknown variables, filters and unclosed braces are errors", () => {
  const errors = (text) => parseTemplate(text).errors;
  assert.equal(errors("{{clipboard}}").length, 1);
  assert.equal(errors("{{input.length}}").length, 1);
  assert.equal(errors("{{params}}").length, 1);
  assert.equal(errors("{{steps.has space}}").length, 1);
  assert.equal(errors("{{input | eval}}").length, 1);
  assert.equal(errors("{{input | trim:3}}").length, 1);
  assert.equal(errors("{{input | truncate}}").length, 1);
  assert.equal(errors("{{input | truncate:0}}").length, 1);
  assert.equal(errors("{{input | truncate:100001}}").length, 1);
  assert.equal(errors("{{}}").length, 1);
  assert.equal(errors("hello {{input").length, 1);
});

test("rendering applies each filter in order", () => {
  const values = { input: "  Hello World\nsecond line  ", params: { n: 3 } };
  assert.equal(renderTemplate("{{input | trim | first-line | lower}}", values), "hello world");
  assert.equal(renderTemplate("{{input|trim|upper|truncate:5}}", values), "HELLO");
  assert.equal(renderTemplate("q={{input | trim | first-line | url}}", values), "q=Hello%20World");
  assert.equal(renderTemplate("{{input | json}}", { input: 'say "hi"' }), '"say \\"hi\\""');
  assert.equal(renderTemplate("{{input | truncate:2}}", { input: "😀😀😀" }), "😀😀");
  assert.equal(renderTemplate("{{params.n}} {{params.missing}}|{{steps.constructor}}", values), "3 |");
});

test("substitution happens once: a value that contains {{…}} stays literal", () => {
  const values = { input: "{{secret.token}} {{params.n}}", secret: { token: "SECRET" }, params: { n: "1" } };
  assert.equal(renderTemplate("<{{input}}>", values), "<{{secret.token}} {{params.n}}>");
  assert.deepEqual(renderValue({ a: ["{{input}}", 2], b: "{{params.n}}" }, values), { a: ["{{secret.token}} {{params.n}}", 2], b: "1" });
});

test("{{steps.x}} only names an earlier step, and one that has an output", () => {
  const later = withSteps([
    { type: "copy", text: "{{steps.after}}" },
    { id: "after", type: "transform", op: "trim", text: "{{input}}" },
  ]);
  assert.deepEqual(errorPaths(later), ["steps[0].text"]);
  const self = withSteps([{ id: "me", type: "transform", op: "trim", text: "{{steps.me}}" }]);
  assert.deepEqual(errorPaths(self), ["steps[0].text"]);
  const silent = withSteps([
    { id: "c", type: "copy", text: "{{input}}" },
    { type: "show", text: "{{steps.c}}" },
  ]);
  assert.match(messages(silent)[0], /has no output/);
  const fine = withSteps([
    { id: "a", type: "transform", op: "trim", text: "{{input}}" },
    { type: "copy", text: "{{steps.a}}" },
    { type: "show", text: "{{steps.a}}" },
  ]);
  assert.deepEqual(errorPaths(fine), []);
});

test("{{prev}} needs an earlier step with an output; steps without one are skipped over", () => {
  assert.deepEqual(errorPaths(withSteps([{ type: "copy", text: "{{prev}}" }])), ["steps[0].text"]);
  assert.deepEqual(errorPaths(withSteps([{ type: "copy", text: "x" }, { type: "show", text: "{{prev}}" }])), ["steps[1].text"]);
  const skipped = withSteps([
    { type: "transform", op: "upper", text: "{{input}}" },
    { type: "copy", text: "{{prev}}" },
    { type: "show", text: "{{prev}}" },
  ]);
  assert.deepEqual(errorPaths(skipped), []);
});

test("{{params.x}} must be a declared param, and {{input}} needs text input", () => {
  assert.deepEqual(errorPaths(withSteps([{ type: "copy", text: "{{params.lang}}" }])), ["steps[0].text"]);
  const declared = withSteps([{ type: "copy", text: "{{params.lang}}" }], { params: [{ id: "lang", label: "Lang", type: "text" }] });
  assert.deepEqual(errorPaths(declared), []);
  const none = localAction({ accepts: { input: "none" }, steps: [{ type: "copy", text: "{{input}}" }] });
  assert.deepEqual(errorPaths(none), ["steps[0].text"]);
  const unset = localAction({ accepts: undefined, steps: [{ type: "copy", text: "{{input}}" }] });
  assert.deepEqual(errorPaths(unset), ["steps[0].text"]);
});

test("{{secret.*}} is only allowed in an http step's header values and body", () => {
  const http = (over) => withSteps([{ type: "http", method: "POST", url: "https://api.example.com/", ...over }]);
  assert.deepEqual(errorPaths(http({ headers: { "X-Key": "{{secret.key}}" } })), []);
  assert.deepEqual(errorPaths(http({ body: "key={{secret.key}}" })), []);
  assert.deepEqual(errorPaths(http({ json: { auth: { key: "{{secret.key}}" } } })), []);
  assert.deepEqual(errorPaths(http({ url: "https://api.example.com/?key={{secret.key}}" })), ["steps[0].url"]);
  const elsewhere = [
    { type: "copy", text: "{{secret.key}}" },
    { type: "show", text: { "zh-CN": "{{secret.key}}", en: "x" } },
    { type: "openUrl", url: "https://a.com/?k={{secret.key}}" },
    { type: "paste", text: "{{secret.key}}" },
    { type: "ai", prompt: "{{secret.key}}", text: "x" },
    { type: "run", program: "curl", args: ["{{secret.key}}"] },
    { type: "todo", title: "{{secret.key}}" },
    { type: "transform", op: "template", text: "{{secret.key}}" },
  ];
  elsewhere.forEach((step) => {
    const found = messages(withSteps([step]));
    assert.equal(found.length, 1, JSON.stringify(step));
    assert.match(found[0], /secret/);
  });
});

test("a URL's scheme and host are written out; templates only after the host", () => {
  assert.deepEqual(urlTarget("https://API.GitHub.com:8443/search?q={{input}}"), { scheme: "https", host: "api.github.com:8443" });
  assert.deepEqual(urlTarget("https://例子.测试/{{input}}"), { scheme: "https", host: "xn--fsqu00a.xn--0zwm56d" });
  assert.deepEqual(urlTarget("mailto:{{input}}", ["https", "http", "mailto"]), { scheme: "mailto", host: null });
  assert.ok(urlTarget("mailto:a@b.com").error);
  for (const url of ["{{input}}", "https://{{input}}/", "https://a.com{{input}}", "https://a.com:{{input}}/", "https://{{input}}@a.com/", "https://a@b.com/", "//a.com/", "https:a.com/", "https:// a.com/", "https://a.com\\/"]) {
    assert.ok(urlTarget(url).error, url);
  }
});

test("a template that does not parse fails the action at that field", () => {
  const doc = withSteps([{ type: "copy", text: "{{input | rot13}}" }]);
  assert.equal(checkAction(doc).ok, false);
  assert.deepEqual(errorPaths(doc), ["steps[0].text"]);
});
