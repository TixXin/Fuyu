import assert from "node:assert/strict";
import test from "node:test";
import { backupBeforeUpdate, prepareUpdateBackupRestore, prepareUpdateRollback } from "../../../src/desktop/ui/lib/settings-backup/api.ts";

const OLDEST = "pre-update-0.4.0-20261201-100000";

async function sentToRust(ask) {
  const calls = [];
  const stored = [["fuyu-settings", "{}"], ["other", "x"]];
  const previousWindow = globalThis.window;
  globalThis.window = {
    localStorage: {
      length: stored.length,
      key: (index) => stored[index]?.[0] ?? null,
      getItem: (key) => stored.find(([name]) => name === key)?.[1] ?? null,
    },
    __TAURI_INTERNALS__: { invoke: async (command, args) => { calls.push({ command, args }); return {}; } },
  };
  try {
    await ask();
  } finally {
    if (previousWindow === undefined) delete globalThis.window;
    else globalThis.window = previousWindow;
  }
  return calls;
}

test("going back a version tells Rust which version it is for and what the page held", async () => {
  const calls = await sentToRust(() => prepareUpdateRollback(OLDEST, "0.4.0", { "fuyu-settings": "{\"v\":1}" }));
  assert.deepEqual(calls, [{
    command: "update_backup_restore",
    args: { id: OLDEST, rollback: { toVersion: "0.4.0", localStorage: "{\"fuyu-settings\":\"{\\\"v\\\":1}\"}" } },
  }]);
});

test("restoring a backup from the settings carries no version, so it applies on any version, but what the page held", async () => {
  const calls = await sentToRust(() => prepareUpdateBackupRestore(OLDEST, { "fuyu-settings": "{}" }));
  assert.deepEqual(calls, [{ command: "update_backup_restore", args: { id: OLDEST, localStorage: "{\"fuyu-settings\":\"{}\"}" } }]);
});

test("the backup made before going back names the one that is about to be restored", async () => {
  const localStorage = "{\"fuyu-settings\":\"{}\"}";
  assert.deepEqual(await sentToRust(() => backupBeforeUpdate("0.4.0", OLDEST)), [
    { command: "update_backup_create", args: { toVersion: "0.4.0", localStorage, keepId: OLDEST } },
  ]);
  assert.deepEqual(await sentToRust(() => backupBeforeUpdate("0.4.2")), [
    { command: "update_backup_create", args: { toVersion: "0.4.2", localStorage, keepId: null } },
  ]);
});
