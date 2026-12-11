import assert from "node:assert/strict";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { checkAllPlugins, checkPluginCss, checkPluginLocaleSources } from "../../../scripts/check/check-plugins.mjs";

const REPO_ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

test("checkPluginCss accepts public tokens, distinct light-dark pairs, plugin-local variables, and paired color-scheme", () => {
  const css = `
.demo {
  color-scheme: dark;
  --demo-badge: light-dark(#15803d, #4ade80);
  color: var(--fuyu-plugin-text);
  background: color-mix(in srgb, var(--fuyu-plugin-accent) 14%, var(--fuyu-plugin-surface));
  border: 1px solid var(--demo-badge);
  white-space: nowrap;
}
:where(.island-light) .demo {
  color-scheme: light;
}
`;
  const result = checkPluginCss(css, { file: "demo.css", ownProperties: new Set(["--demo-badge"]) });
  assert.deepEqual(result.problems, []);
  assert.equal(result.usesThemeToken, true);
});

test("checkPluginCss rejects bare color literals, identical light-dark, single-mode fallbacks, internal vars, and OS-bound theme rules", () => {
  const bad = `
@media (prefers-color-scheme: dark) {
  .a { color: var(--fuyu-plugin-text); }
}
.b {
  color-scheme: dark;
  color: #ffffff;
  background: rgba(0, 0, 0, 0.5);
  background-image: linear-gradient(90deg, #111, #222);
  border-color: var(--fuyu-plugin-warning, #d97706);
  outline-color: light-dark(#ffffff, #ffffff);
  fill: var(--color-white-a06);
  --custom-bare: hsl(210, 50%, 50%);
}
.c {
  color-scheme: light dark;
}
`;
  const { problems } = checkPluginCss(bad, { file: "bad.css" });
  assert.ok(problems.some((p) => p.includes("prefers-color-scheme")), `expected prefers-color-scheme error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("#ffffff")), `expected bare hex error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("rgba(0, 0, 0, 0.5)")), `expected rgba error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("linear-gradient")), `expected background-image bare color error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("#d97706")), `expected single-mode var fallback error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("identical light and dark")), `expected identical light-dark error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("--color-white-a06")), `expected disallowed internal var error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("--custom-bare")), `expected bare custom property color error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("color-scheme: light dark")), `expected light dark error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("without a matching .island-light")), `expected unpaired dark scheme error, got ${problems.join("\n")}`);
});

test("checkPluginLocaleSources enforces bilingual metadata, ctx.locale consumption, and forbids static navigator.language or localStorage reads", () => {
  const manifest = {
    fuyu: {
      displayName: { "zh-CN": "示例", en: "Demo" },
      description: { "zh-CN": "说明", en: "Description" },
    },
  };
  assert.deepEqual(
    checkPluginLocaleSources([{ file: "src/island.tsx", content: "export default function apply(ctx) { return ctx.locale.current; }" }], {
      label: "@fuyu/demo",
      hasClientUi: true,
      manifest,
    }),
    [],
  );

  const missingLocale = checkPluginLocaleSources(
    [
      { file: "src/text.ts", content: "export const text = textFor(navigator.language);\n" },
      { file: "src/island.tsx", content: "const x = localStorage.getItem('fuyu-locale');\n" },
    ],
    {
      label: "@fuyu/broken",
      hasClientUi: true,
      manifest: { fuyu: { displayName: { "zh-CN": "坏" }, description: { en: "Broken" } } },
    },
  );
  assert.ok(missingLocale.some((p) => p.includes("displayName.en")));
  assert.ok(missingLocale.some((p) => p.includes("description.zh-CN")));
  assert.ok(missingLocale.some((p) => p.includes("localStorage")));
  assert.ok(missingLocale.some((p) => p.includes("navigator.language")));
  assert.ok(missingLocale.some((p) => p.includes("must read ctx.locale")));
});

test("checkPluginCss forbids visible scrollbar declarations on island styles while allowing hidden scrollbars and settings styles", () => {
  const ok = `
.list {
  color: var(--fuyu-plugin-text);
  overflow-y: auto;
  scrollbar-width: none;
}
.list::-webkit-scrollbar {
  display: none;
}
`;
  assert.deepEqual(checkPluginCss(ok, { file: "plugins/v3/official/demo/src/styles.css" }).problems, []);

  const bad = `
.list {
  color: var(--fuyu-plugin-text);
  scrollbar-width: thin;
  scrollbar-color: var(--fuyu-plugin-border) transparent;
}
.list::-webkit-scrollbar {
  width: 4px;
}
.list::-webkit-scrollbar-thumb {
  background: var(--fuyu-plugin-border);
}
`;
  const { problems } = checkPluginCss(bad, { file: "plugins/v3/official/demo/src/styles.css" });
  assert.ok(problems.some((p) => p.includes("scrollbar-width: thin")), `expected scrollbar-width error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("scrollbar-color")), `expected scrollbar-color error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("display: none")), `expected ::-webkit-scrollbar hide error, got ${problems.join("\n")}`);
  assert.ok(problems.some((p) => p.includes("::-webkit-scrollbar-thumb")), `expected ::-webkit-scrollbar-thumb error, got ${problems.join("\n")}`);
  assert.deepEqual(checkPluginCss(bad, { file: "plugins/v3/official/demo/src/settings.css" }).problems, []);
});

test("checkAllPlugins passes across the repository's official plugins, template, and plugin-base", () => {
  const { problems, checkedCount } = checkAllPlugins(REPO_ROOT);
  assert.ok(checkedCount >= 17, `expected at least 17 official plugins, checked ${checkedCount}`);
  assert.deepEqual(problems, []);
});
