import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { PLUGIN_THEME_TOKENS, pluginTokensCss, pluginViewPillCss, SLOT_THEME } from "../../../packages/plugin-base/src/protocol.mjs";
import { checkPluginCss } from "../../../scripts/check/check-plugins.mjs";

const read = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), "utf8");
const declared = (css) => [...new Set([...css.matchAll(/^\s*(--fuyu-plugin-[\w-]+)\s*:/gm)].map((match) => match[1]))];
const used = (source) => [...new Set([...source.matchAll(/var\(\s*(--[\w-]+)/g)].map((match) => match[1]))];

test("the island's plugin slot defines exactly the public theme variables", () => {
  assert.deepEqual(declared(read("src/desktop/ui/features/plugin-kernel/PluginSlot.css")).sort(), [...SLOT_THEME].sort());
});

test("the slot sets color-scheme for the dark island and the light one, so light-dark() follows the island", () => {
  const css = read("src/desktop/ui/features/plugin-kernel/PluginSlot.css");
  const rule = (selector) => new RegExp(`^${selector.replace(/\./g, "\\.")} \\{([^}]*)\\}`, "m").exec(css)?.[1] ?? "";
  assert.match(rule(".plugin-slot"), /color-scheme:\s*dark;/);
  assert.match(rule(".island-light .plugin-slot"), /color-scheme:\s*light;/);
  assert.deepEqual(declared(rule(".island-light .plugin-slot")).filter((name) => !SLOT_THEME.includes(name)), []);
});

test("the public theme variables all start with --fuyu-plugin- and are unique", () => {
  assert.ok(SLOT_THEME.every((name) => name.startsWith("--fuyu-plugin-")));
  assert.equal(new Set(SLOT_THEME).size, SLOT_THEME.length);
});

test("the example plugin colors itself only with the public theme variables", () => {
  const names = used(read("packages/plugin-base/examples/hello/island.js"));
  assert.ok(names.length > 0);
  assert.deepEqual(names.filter((name) => !SLOT_THEME.includes(name)), []);
});

test("plugin-base exports canonical dark/light design tokens matching tokens.css and shot harness", () => {
  assert.deepEqual(Object.keys(PLUGIN_THEME_TOKENS), [...SLOT_THEME]);
  assert.ok(SLOT_THEME.includes("--fuyu-plugin-success"));
  assert.ok(SLOT_THEME.includes("--fuyu-plugin-info"));
  assert.equal(read("packages/plugin-base/src/client/tokens.css").replace(/\r\n/g, "\n"), pluginTokensCss());
  assert.deepEqual(declared(read("packages/plugin-cli/src/shots/harness.mjs")).sort(), [...SLOT_THEME].sort());
});

test("pluginViewPillCss emits valid plugin-safe CSS matching the view-controls spec", () => {
  const css = pluginViewPillCss(".demo-pill");
  const check = checkPluginCss(css, { file: "virtual-view-pill.css" });
  assert.deepEqual(check.problems, []);
  assert.equal(check.usesThemeToken, true);
  assert.match(css, /\.demo-pill\s*\{[\s\S]*min-height:\s*24px;[\s\S]*min-width:\s*24px;/);
  assert.match(css, /\.demo-pill:focus-visible\s*\{[\s\S]*outline:/);
  assert.match(css, /@container\s*\(max-width:\s*440px\)[\s\S]*\.demo-pill__label\s*\{\s*display:\s*none;/);
  assert.match(css, /@media\s*\(prefers-reduced-motion:\s*reduce\)/);
});
