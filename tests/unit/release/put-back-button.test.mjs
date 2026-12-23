import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/timer.ts";

test("the island and the system notification name the button that opens the screenshot settings the same", () => {
  const source = readFileSync(new URL("../../../src/desktop/tauri/crates/fuyu-kernel/src/system/update/prefs.rs", import.meta.url), "utf8");
  const labels = /PUT_BACK_SCREENSHOTS\) \{\s*return Some\(match locale \{\s*Locale::Chinese => "([^"]+)",\s*Locale::English => "([^"]+)"/.exec(source);
  assert.deepEqual([zhCN.breaks.cleanUpScreenshots, en.breaks.cleanUpScreenshots], labels?.slice(1));
});
