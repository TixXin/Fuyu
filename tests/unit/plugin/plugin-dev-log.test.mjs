import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { DevLog } from "../../../packages/plugin-base/src/host/dev-log.mjs";
import { normalizeDevLog } from "../../../src/desktop/ui/windows/settings/pluginDevLog.ts";

const dir = mkdtempSync(join(tmpdir(), "plugin-dev-log-"));
after(() => rmSync(dir, { recursive: true, force: true }));

test("the settings window reads what the host writes to a development log", () => {
  const log = new DevLog({ dir, ctx: { loader: { entries: () => [{ options: { id: "@ann/chatty", source: "dev" } }] } } });
  log.statuses([{ id: "@ann/chatty", source: "dev", state: "loading" }]);
  log.statuses([{ id: "@ann/chatty", source: "dev", state: "failed", error: "Error: broken on purpose" }]);
  log.windowRecords("@ann/chatty", "island", [{ level: "error", source: "error", text: "TypeError: x is undefined" }]);
  log.write("@ann/chatty", { kind: "reload", level: "info" });
  log.write("@ann/chatty", { kind: "status", level: "info", state: "waiting", waitingFor: ["weather/v1"] });

  const lines = normalizeDevLog(log.recent("@ann/chatty"));
  assert.deepEqual(
    lines.map(({ kind, level, window, text }) => [kind, level, window, text]),
    [
      ["status", "error", null, "failed: Error: broken on purpose"],
      ["error", "error", "island", "TypeError: x is undefined"],
      ["reload", "info", null, "reload"],
      ["status", "info", null, "waiting: weather/v1"],
    ],
  );
  assert.ok(lines.every((line) => typeof line.at === "number"));
  assert.deepEqual(normalizeDevLog(null), []);
  assert.deepEqual(normalizeDevLog({ records: [{ kind: "log" }, "junk"] }), []);
});
