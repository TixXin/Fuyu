import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { checkKeyBindings } from "../../../packages/plugin-cli/src/lint/keys.mjs";

const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-keys-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let next = 0;

function plugin(source) {
  const dir = join(scratch, String(++next));
  mkdirSync(join(dir, "src"), { recursive: true });
  writeFileSync(join(dir, "src", "island.tsx"), source);
  return dir;
}

const codes = (dir) => checkKeyBindings(dir).map((issue) => `${issue.code} ${issue.message.match(/"(.*?)"/)?.[1]}`);

test("shortcuts the island keeps are reported, whichever way the modifier is spelled", () => {
  const dir = plugin('ctx.keys.bind("Escape", close);\nctx.keys.bind("cmd+,", open);\nctx.keys.bind(\'Alt+3\', jump);\nctx.keys.bind("Mod+K", search);');
  assert.deepEqual(codes(dir), ["reserved-key Escape", "reserved-key cmd+,", "reserved-key Alt+3"]);
});

test("a shortcut that cannot be read is reported once, and computed shortcuts are left to the runtime", () => {
  const dir = plugin('ctx.keys.bind("Hyper+K", a);\nctx.keys.bind("Hyper+K", b);\nctx.keys.bind(`Mod+${letter}`, c);\nctx.keys.bind(combo, d);\nctx.keys .bind ( "Shift+Escape" , e);');
  assert.deepEqual(codes(dir), ["bad-key-combo Hyper+K"]);
});
