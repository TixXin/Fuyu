import assert from "node:assert/strict";
import test from "node:test";
import { compare, scanSource } from "../../../scripts/check/check-i18n.mjs";

test("detects hardcoded Chinese and English UI copy in JSX text, expressions, and attributes", () => {
  const source = `
    export function Demo({ ok }: { ok: boolean }) {
      return (
        <section aria-label="关闭窗口" title={ok ? "Save changes" : "Cancel"}>
          <button type="button">立即保存</button>
          <input placeholder="Type a query" />
          <span>{ok ? "已完成" : "Loading..."}</span>
        </section>
      );
    }
  `;
  const hits = scanSource("src/desktop/ui/features/demo/Demo.tsx", source);
  assert.deepEqual(
    hits.map((hit) => hit.kind),
    ["attr-cjk", "attr-en", "attr-en", "jsx-cjk", "attr-en", "jsx-cjk", "jsx-en"],
  );
});

test("ignores universal keycaps, units, URLs, CLI commands, and brand names in JSX", () => {
  const source = `
    export function Clean({ id, used, total }: { id: string; used: number; total: number }) {
      return (
        <section aria-label={\`CPU \${used}%\`} title="AI Agent">
          <kbd>Esc</kbd>
          <kbd>Tab</kbd>
          <span>px</span>
          <span>ms</span>
          <span>Node.js</span>
          <code>{\`fuyu-plugin diag \${id}\`}</code>
          <input placeholder="https://example.com/v1" />
          <input placeholder="1Password.app, Bitwarden.app" />
          <span>{\`\${used} / \${total} GB\`}</span>
        </section>
      );
    }
  `;
  assert.deepEqual(scanSource("src/desktop/ui/features/demo/Clean.tsx", source), []);
});

test("detects untranslated English in zhCN strings/functions and stray CJK in en blocks", () => {
  const source = `
    export const zhCN = {
      ok: "确定",
      brand: "AI Agent",
      missed: "Nothing scheduled for later",
      missedFn: (title: string) => \`Delete scheduled task: \${title}\`,
    };
    export const en = {
      ok: "OK",
      brand: "AI Agent",
      stray: "Click 确定 to continue",
      strayFn: (n: number) => \`共 \${n} items\`,
    };
  `;
  const hits = scanSource("src/desktop/ui/i18n/sections/demo.ts", source);
  assert.deepEqual(
    hits.map((hit) => hit.kind),
    ["zh-en", "zh-en", "en-cjk", "en-cjk"],
  );
});

test("also audits official v3 plugin text.ts and JSX files", () => {
  const pluginText = `
    const zhCN = { title: "倒数日", missed: "No dates yet" };
    const en = { title: "倒数日", missed: "No dates yet" };
    export const TEXT = { "zh-CN": zhCN, en };
  `;
  const hits = scanSource("plugins/v3/official/demo/src/text.ts", pluginText);
  assert.deepEqual(
    hits.map((hit) => hit.kind),
    ["zh-en", "en-cjk"],
  );
  const pluginJsx = `export const View = () => <input aria-label="日期" />;`;
  assert.equal(scanSource("plugins/v3/official/demo/src/view.tsx", pluginJsx).length, 1);
});

test("compare enforces a shrink-only allowlist", () => {
  assert.deepEqual(compare({ a: 2 }, { a: 2 }), []);
  assert.equal(compare({ a: 3 }, { a: 2 }).length, 1);
  assert.equal(compare({ a: 1 }, { a: 2 }).length, 1);
  assert.equal(compare({}, { a: 2 }).length, 1);
  assert.equal(compare({ b: 1 }, {}).length, 1);
});
