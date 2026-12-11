import assert from "node:assert/strict";
import { test } from "node:test";
import { scopeCss, scopeSelectorOf } from "../src/scopeCss.mjs";
import { build } from "../src/index.mjs";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { copyFixture, writeFiles } from "./helpers.mjs";

const PLUGIN = "@fuyu/demo";
const SCOPE = scopeSelectorOf(PLUGIN);
const flat = (css) => css.replace(/\s+/g, " ").trim();

test("plain selectors are put under the plugin's own slot, every one of a list", () => {
  const { css, found } = scopeCss(".row, .row > .label:hover, a[href='{x}'] { color: red; }", PLUGIN);
  assert.equal(flat(css), `${SCOPE} .row, ${SCOPE} .row > .label:hover, ${SCOPE} a[href='{x}'] { color: red; }`);
  assert.deepEqual(found, []);
});

test("the island's theme and stage classes stay outside the scope", () => {
  const { css, found } = scopeCss(".island-light .row { color: black; } :where(.island-light) .x { color: red; } .island__notch-wing > .y { gap: 0; }", PLUGIN);
  assert.equal(flat(css), `.island-light ${SCOPE} .row { color: black; } :where(.island-light) ${SCOPE} .x { color: red; } .island__notch-wing ${SCOPE} .y { gap: 0; }`);
  assert.deepEqual(found.map((item) => item.kind), ["host", "host", "host"]);
});

test(":root, html and body become the slot itself and are reported", () => {
  const { css, found } = scopeCss(":root { --a: 1; } body .row { margin: 0; } html, .ok { padding: 0; }", PLUGIN);
  assert.equal(flat(css), `${SCOPE} { --a: 1; } ${SCOPE} .row { margin: 0; } ${SCOPE}, ${SCOPE} .ok { padding: 0; }`);
  assert.deepEqual(found.map((item) => [item.kind, item.selector]), [["document", ":root"], ["document", "body .row"], ["document", "html"]]);
});

test("a rule on .plugin-slot is merged into the scope instead of nested under it", () => {
  assert.equal(flat(scopeCss(".plugin-slot .row { gap: 4px; }", PLUGIN).css), `${SCOPE}.plugin-slot .row { gap: 4px; }`);
  assert.equal(flat(scopeCss(".plugin-slot-like { gap: 4px; }", PLUGIN).css), `${SCOPE} .plugin-slot-like { gap: 4px; }`);
});

test("media and supports blocks are scoped inside, keyframes and font faces are left alone", () => {
  const source = "@media (max-width: 300px) { .row { gap: 0; } } @supports (display: grid) { .grid { display: grid; } } @keyframes spin { from { opacity: 0; } to { opacity: 1; } } @font-face { font-family: X; src: url(x.woff2); }";
  const { css } = scopeCss(source, PLUGIN);
  assert.equal(
    flat(css),
    `@media (max-width: 300px) { ${SCOPE} .row { gap: 0; } } @supports (display: grid) { ${SCOPE} .grid { display: grid; } } @keyframes spin { from { opacity: 0; } to { opacity: 1; } } @font-face { font-family: X; src: url(x.woff2); }`,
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
