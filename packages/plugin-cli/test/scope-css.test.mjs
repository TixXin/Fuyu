import assert from "node:assert/strict";
import { test } from "node:test";
import { scopeCss, scopeHashOf, scopeSelectorOf } from "../src/scopeCss.mjs";
import { build } from "../src/index.mjs";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { copyFixture, writeFiles } from "./helpers.mjs";

const PLUGIN = "@fuyu/demo";
const SCOPE = scopeSelectorOf(PLUGIN);
const HASH = scopeHashOf(PLUGIN);
const flat = (css) => css.replace(/\s+/g, " ").trim();

test("plain selectors are put under the plugin's own slot, every one of a list", () => {
  const { css, found } = scopeCss(".row, .row > .label:hover, a[href='{x}'] { color: red; }", PLUGIN);
  assert.equal(flat(css), `${SCOPE} .row, ${SCOPE} .row > .label:hover, ${SCOPE} a[href='{x}'] { color: red; }`);
  assert.deepEqual(found, []);
});

test("the island's theme and stage classes stay outside the scope, while plugin .island-* classes stay scoped", () => {
  const { css, found } = scopeCss(".island-light .row { color: black; } :where(.island-light) .x { color: red; } .island__notch-wing > .y { gap: 0; } .island-dark .z { opacity: 1; }", PLUGIN);
  assert.equal(flat(css), `.island-light ${SCOPE} .row { color: black; } :where(.island-light) ${SCOPE} .x { color: red; } .island__notch-wing ${SCOPE} .y { gap: 0; } .island-dark ${SCOPE} .z { opacity: 1; }`);
  assert.deepEqual(found.map((item) => item.kind), ["host", "host", "host", "host"]);

  const own = scopeCss(".island-card { padding: 8px; } .island-timer .digits { font-size: 14px; } .side-dock-btn { color: red; } .side-dock-item:hover { opacity: 0.9; } .island-light-card { border: 0; } .settings-stage-card { margin: 0; }", PLUGIN);
  assert.equal(
    flat(own.css),
    `${SCOPE} .island-card { padding: 8px; } ${SCOPE} .island-timer .digits { font-size: 14px; } ${SCOPE} .side-dock-btn { color: red; } ${SCOPE} .side-dock-item:hover { opacity: 0.9; } ${SCOPE} .island-light-card { border: 0; } ${SCOPE} .settings-stage-card { margin: 0; }`,
  );
  assert.deepEqual(own.found, []);
});

test(":root, html and body become the slot itself, and compound document selectors keep qualifiers outside the slot", () => {
  const { css, found } = scopeCss(":root { --a: 1; } body .row { margin: 0; } html, .ok { padding: 0; }", PLUGIN);
  assert.equal(flat(css), `${SCOPE} { --a: 1; } ${SCOPE} .row { margin: 0; } ${SCOPE}, ${SCOPE} .ok { padding: 0; }`);
  assert.deepEqual(found.map((item) => [item.kind, item.selector]), [["document", ":root"], ["document", "body .row"], ["document", "html"]]);

  const compound = scopeCss("html.dark .btn { color: white; } :root[data-x] { --a: 2; } :root[data-theme='light'] .card { color: black; } body.compact > .row { gap: 2px; }", PLUGIN);
  assert.equal(
    flat(compound.css),
    `html.dark ${SCOPE} .btn { color: white; } :root[data-x] ${SCOPE} { --a: 2; } :root[data-theme='light'] ${SCOPE} .card { color: black; } body.compact ${SCOPE} .row { gap: 2px; }`,
  );
  assert.deepEqual(compound.found.map((item) => item.kind), ["document", "document", "document", "document"]);
});

test("a rule on .plugin-slot is merged into the scope instead of nested under it", () => {
  assert.equal(flat(scopeCss(".plugin-slot .row { gap: 4px; }", PLUGIN).css), `${SCOPE}.plugin-slot .row { gap: 4px; }`);
  assert.equal(flat(scopeCss(".plugin-slot-like { gap: 4px; }", PLUGIN).css), `${SCOPE} .plugin-slot-like { gap: 4px; }`);
});

test("keyframes are renamed per plugin and animation references are rewritten without touching keywords or host animations", () => {
  const source = [
    "@keyframes pulse { from { opacity: 0; } to { opacity: 1; } }",
    "@-webkit-keyframes slide { from { transform: translateY(4px); } to { transform: none; } }",
    ".dot { animation: pulse 1.2s ease-in-out infinite forwards, host-spin 1s linear; }",
    ".pill { animation-name: pulse, none, slide !important; }",
    ".other { animation: none; }",
  ].join(" ");
  const { css } = scopeCss(source, PLUGIN);
  assert.equal(
    flat(css),
    [
      `@keyframes pulse--fuyu-${HASH} { from { opacity: 0; } to { opacity: 1; } }`,
      `@-webkit-keyframes slide--fuyu-${HASH} { from { transform: translateY(4px); } to { transform: none; } }`,
      `${SCOPE} .dot { animation: pulse--fuyu-${HASH} 1.2s ease-in-out infinite forwards, host-spin 1s linear; }`,
      `${SCOPE} .pill { animation-name: pulse--fuyu-${HASH}, none, slide--fuyu-${HASH} !important; }`,
      `${SCOPE} .other { animation: none; }`,
    ].join(" "),
  );
});

test("property, counter-style and font-face declarations are isolated per plugin and their references rewritten", () => {
  const source = [
    "@property --angle { syntax: '<angle>'; inherits: false; initial-value: 0deg; }",
    "@keyframes spin { from { --angle: 0deg; } to { --angle: 360deg; } }",
    "@counter-style thumbs { system: cyclic; symbols: 'a'; }",
    "@font-face { font-family: 'DemoSans'; src: url(x.woff2); }",
    ".ring { --angle: 10deg; transform: rotate(var(--angle)); transition: --angle 0.2s; animation: spin 1s linear infinite; }",
    "ul.list { list-style: inside thumbs; font-family: 'DemoSans', sans-serif; }",
  ].join(" ");
  const { css } = scopeCss(source, PLUGIN);
  assert.equal(
    flat(css),
    [
      `@property --angle--fuyu-${HASH} { syntax: '<angle>'; inherits: false; initial-value: 0deg; }`,
      `@keyframes spin--fuyu-${HASH} { from { --angle--fuyu-${HASH}: 0deg; } to { --angle--fuyu-${HASH}: 360deg; } }`,
      `@counter-style thumbs--fuyu-${HASH} { system: cyclic; symbols: 'a'; }`,
      `@font-face { font-family: 'DemoSans--fuyu-${HASH}'; src: url(x.woff2); }`,
      `${SCOPE} .ring { --angle--fuyu-${HASH}: 10deg; transform: rotate(var(--angle--fuyu-${HASH})); transition: --angle--fuyu-${HASH} 0.2s; animation: spin--fuyu-${HASH} 1s linear infinite; }`,
      `${SCOPE} ul.list { list-style: inside thumbs--fuyu-${HASH}; font-family: 'DemoSans--fuyu-${HASH}', sans-serif; }`,
    ].join(" "),
  );
});

test("media, supports and @scope blocks stay scoped inside the plugin slot", () => {
  const source = [
    "@media (max-width: 300px) { .row { gap: 0; } }",
    "@supports (display: grid) { .grid { display: grid; } }",
    "@scope (.card) to (.nested) { :scope { padding: 4px; } .btn { color: red; } }",
    "@scope { .bare { color: blue; } }",
  ].join(" ");
  const { css } = scopeCss(source, PLUGIN);
  assert.equal(
    flat(css),
    [
      `@media (max-width: 300px) { ${SCOPE} .row { gap: 0; } }`,
      `@supports (display: grid) { ${SCOPE} .grid { display: grid; } }`,
      `@scope (${SCOPE} .card) to (.nested) { :scope { padding: 4px; } ${SCOPE} .btn { color: red; } }`,
      `@scope (${SCOPE}) { ${SCOPE} .bare { color: blue; } }`,
    ].join(" "),
  );
});

test("comments are dropped and braces inside strings do not end a rule", () => {
  const { css } = scopeCss('/* .ghost { } */ .tag::before { content: "}{"; } @import url("a.css");', PLUGIN);
  assert.equal(flat(css), `${SCOPE} .tag::before { content: "}{"; } @import url("a.css");`);
});

test("the built island part carries both stylesheets and picks the scoped one only on a host that scopes", async () => {
  const dir = copyFixture("hello", (root) => {
    writeFiles(root, { "src/island.css": `${readFileSync(join(root, "src/island.css"), "utf8")}\nbody .fuyu-hello { margin: 0; }\n` });
  });
  const result = await build(dir);
  const island = readFileSync(join(result.outDir, "dist/island.js"), "utf8");
  assert.match(island, /__FUYU_CSS_SCOPE__ === 1/);
  assert.match(island, /:where\(\.plugin-slot\)\[data-plugin=\\?"@someone\/fuyu-hello\\?"\] \.fuyu-hello__count \{/);
  assert.match(island, /\\n\.fuyu-hello__count \{/);
  assert.deepEqual(result.warnings.map((warning) => warning.code), ["css-global-selector"]);
});
