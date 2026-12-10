import assert from "node:assert/strict";
import { test } from "node:test";
import { writeClipboardText } from "../../../src/desktop/ui/lib/crash-report/clipboard.ts";

test("in Tauri mode, uses native clipboard even when browser clipboard rejects after async IPC", async () => {
  const written = [];
  const ok = await writeClipboardText("FuyuDiag summary", {
    isTauri: () => true,
    writeNative: async (text) => {
      written.push(text);
    },
    writeBrowser: async () => {
      throw new Error("NotAllowedError");
    },
  });
  assert.equal(ok, true);
  assert.deepEqual(written, ["FuyuDiag summary"]);
});

test("in Tauri mode, falls back to browser clipboard when native write fails", async () => {
  const written = [];
  const ok = await writeClipboardText("fallback summary", {
    isTauri: () => true,
    writeNative: async () => {
      throw new Error("pasteboard unavailable");
    },
    writeBrowser: async (text) => {
      written.push(text);
    },
  });
  assert.equal(ok, true);
  assert.deepEqual(written, ["fallback summary"]);

  const failed = await writeClipboardText("both fail", {
    isTauri: () => true,
    writeNative: async () => {
      throw new Error("native fail");
    },
    writeBrowser: async () => {
      throw new Error("browser fail");
    },
  });
  assert.equal(failed, false);
});

test("outside Tauri mode, uses browser clipboard without invoking native writer", async () => {
  let nativeCalls = 0;
  const written = [];
  const ok = await writeClipboardText("browser only", {
    isTauri: () => false,
    writeNative: async () => {
      nativeCalls += 1;
    },
    writeBrowser: async (text) => {
      written.push(text);
    },
  });
  assert.equal(ok, true);
  assert.equal(nativeCalls, 0);
  assert.deepEqual(written, ["browser only"]);
});
