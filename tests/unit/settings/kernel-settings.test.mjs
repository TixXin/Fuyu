import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults.ts";
import { isMacOS } from "../../../src/desktop/ui/lib/platform.ts";

const SHELL_KERNEL = fileURLToPath(new URL("../../../src/desktop/tauri/src/kernel/", import.meta.url));
const SHARED_KERNEL = fileURLToPath(new URL("../../../src/desktop/tauri/crates/fuyu-kernel/src/", import.meta.url));

test("the kernel falls back to the same defaults as the page", () => {
  const kernel = JSON.parse(readFileSync(join(SHARED_KERNEL, "background_defaults.json"), "utf8"));
  const page = Object.fromEntries(Object.keys(kernel).map((key) => [key, DEFAULT_SETTINGS[key]]));
  assert.deepEqual(kernel, page);
  assert.equal(DEFAULT_SETTINGS.gameDoNotDisturb, !isMacOS);
});

test("only shell.rs ties the kernel to Tauri", () => {
  const tied = readdirSync(SHELL_KERNEL)
    .filter((name) => name.endsWith(".rs") && name !== "shell.rs")
    .filter((name) => /\btauri(_\w+)?::/.test(readFileSync(join(SHELL_KERNEL, name), "utf8")));
  assert.deepEqual(tied, [], "Background logic sends events through EventSink, so it can move into a crate without Tauri (docs/architecture/headless-kernel-plan.md).");
});
