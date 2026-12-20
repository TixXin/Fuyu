import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { LEGACY_BUILTIN_RUST_CALLERS } from "../../../packages/plugin-base/src/host/rust.mjs";
import { checkCtxRust, countCtxRustCalls } from "../../../scripts/check/check-ctx-rust.mjs";

const REPO_ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

function writeFiles(root, files) {
  for (const [rel, content] of Object.entries(files)) {
    const full = join(root, ...rel.split("/"));
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, typeof content === "string" ? content : `${JSON.stringify(content, null, 2)}\n`);
  }
}

test("countCtxRustCalls detects direct, optional-chained, multiline, aliased, Reflect.get and destructured ctx.rust usages while ignoring comments and string literals", () => {
  const sample = [
    "// ctx.rust.call('ignored')",
    "/* ctx.rust.on('ignored', fn) */",
    'const label = "ctx.rust.call is kernel-only";',
    "const cfg = { rust: true };",
    "await ctx.rust.call('todos.list', null);",
    "const off = ctx?.rust?.on('settings.changed', () => {});",
    "await inner.rust",
    "  .call('todos.save', {});",
    "const { rust } = ctx;",
    "const bridge = ctx.rust;",
    "bridge.call('todos.extra', {});",
    "const ref = Reflect.get(ctx, 'rust');",
  ].join("\n");
  assert.equal(countCtxRustCalls(sample), 6);
});

test("real repository passes checkCtxRust and runtime LEGACY_BUILTIN_RUST_CALLERS matches allowlist", () => {
  const errors = checkCtxRust(REPO_ROOT, { runtimeCallers: LEGACY_BUILTIN_RUST_CALLERS });
  assert.deepEqual(errors, []);
});

test("checkCtxRust allows essential L0 builtins and fails on new callers, extra calls in allowlisted files, stale allowlist entries, or runtime mismatch", (t) => {
  const root = mkdtempSync(join(tmpdir(), "check-ctx-rust-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const baseAllowlist = {
    legacyBuiltinPlugins: ["todos"],
    legacyFiles: {
      "src/desktop/ui/features/todos/host/index.mjs": 2,
    },
  };

  writeFiles(root, {
    "src/desktop/ui/features/builtins.json": {
      format: 1,
      plugins: [
        { id: "updater", kind: "essential", root: "updater", host: "host/index.mjs" },
        { id: "todos", kind: "builtin", root: "todos", host: "host/index.mjs" },
        { id: "search", kind: "builtin", root: "search", host: "host/index.mjs" },
      ],
    },
    "src/desktop/ui/features/updater/host/index.mjs": "export const apply = (ctx) => ctx.rust.call('app.version');\n",
    "src/desktop/ui/features/todos/host/index.mjs": "export function apply(ctx) { ctx.rust.call('a'); ctx.rust.on('b', () => {}); }\n",
    "src/desktop/ui/features/search/host/index.mjs": "export function apply() {}\n",
    "plugins/v3/official/weather/src/host.ts": "export default function apply() {}\n",
    "scripts/check/ctx-rust-allowlist.json": baseAllowlist,
  });

  assert.deepEqual(checkCtxRust(root, { runtimeCallers: ["todos"] }), []);

  assert.ok(
    checkCtxRust(root, { runtimeCallers: ["todos", "search"] }).some((msg) => /LEGACY_BUILTIN_RUST_CALLERS/.test(msg)),
  );

  writeFiles(root, {
    "plugins/v3/official/weather/src/host.ts": "export default (ctx) => ctx.rust.call('weather.get');\n",
  });
  assert.ok(checkCtxRust(root, { runtimeCallers: ["todos"] }).some((msg) => /plugins\/v3\/official\/weather/.test(msg)));

  writeFiles(root, {
    "plugins/v3/official/weather/src/host.ts": "export default function apply() {}\n",
    "src/desktop/ui/features/search/host/index.mjs": "export const apply = (ctx) => ctx.rust.call('search.run');\n",
  });
  assert.ok(checkCtxRust(root, { runtimeCallers: ["todos"] }).some((msg) => /search\/host\/index\.mjs/.test(msg)));

  writeFiles(root, {
    "src/desktop/ui/features/search/host/index.mjs": "export function apply() {}\n",
    "src/desktop/ui/features/todos/host/index.mjs": "export function apply(ctx) { ctx.rust.call('a'); ctx.rust.call('c'); ctx.rust.on('b', () => {}); }\n",
  });
  assert.ok(checkCtxRust(root, { runtimeCallers: ["todos"] }).some((msg) => /todos\/host\/index\.mjs/.test(msg)));

  writeFiles(root, {
    "src/desktop/ui/features/todos/host/index.mjs": "export function apply(ctx) { ctx.rust.call('a'); }\n",
  });
  assert.ok(checkCtxRust(root, { runtimeCallers: ["todos"] }).some((msg) => /todos\/host\/index\.mjs/.test(msg)));

  writeFiles(root, {
    "src/desktop/ui/features/todos/host/index.mjs": "export function apply(ctx) { ctx.rust.call('a'); ctx.rust.on('b', () => {}); }\n",
    "src/desktop/ui/features/search/host/test/sneaky.mjs": "export const run = (ctx) => { const b = ctx.rust; return b.call('x'); };\n",
  });
  assert.ok(
    checkCtxRust(root, { runtimeCallers: ["todos"] }).some((msg) => /search\/host\/test\/sneaky\.mjs/.test(msg)),
  );
});
