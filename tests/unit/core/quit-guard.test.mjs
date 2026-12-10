import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/common.ts";
import {
  APP_QUIT_CONFIRM_EVENT,
  DEFAULT_QUIT_CONFIRM_MS,
  clampQuitConfirmDuration,
} from "../../../src/desktop/ui/lib/quit-guard/timing.ts";

function mountUseQuitConfirm(initialEnabled) {
  let enabled = initialEnabled;
  let cursor = 0;
  let dirty = false;
  let value = false;
  let seq = 0;
  const slots = [];
  const timers = new Map();
  let pending = [];
  let listener = null;
  let unlistened = 0;
  let resolveListen = null;

  const react = {
    useState(init) {
      const idx = cursor++;
      if (!(idx in slots)) slots[idx] = typeof init === "function" ? init() : init;
      return [
        slots[idx],
        (next) => {
          const updated = typeof next === "function" ? next(slots[idx]) : next;
          if (!Object.is(updated, slots[idx])) {
            slots[idx] = updated;
            dirty = true;
          }
        },
      ];
    },
    useEffect(effect, deps) {
      const idx = cursor++;
      const prev = slots[idx];
      if (!prev || deps.some((d, i) => !Object.is(d, prev.deps[i]))) {
        pending.push(() => {
          prev?.cleanup?.();
          slots[idx] = { deps, cleanup: effect() };
        });
      }
    },
  };

  const api = {
    listenQuitConfirm(handler) {
      listener = handler;
      return new Promise((resolve) => {
        resolveListen = () => {
          resolve(() => {
            unlistened += 1;
          });
        };
      });
    },
  };

  const code = ts.transpileModule(
    readFileSync(new URL("../../../src/desktop/ui/lib/quit-guard/useQuitConfirm.ts", import.meta.url), "utf8"),
    { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } },
  ).outputText;

  const exports = {};
  const win = {
    setTimeout(cb, delay) {
      const id = ++seq;
      timers.set(id, { cb, delay });
      return id;
    },
    clearTimeout(id) {
      timers.delete(id);
    },
  };
  runInNewContext(code, {
    exports,
    require: (id) => (id === "react" ? react : api),
    window: win,
    console,
  });

  const render = (nextEnabled = enabled) => {
    enabled = nextEnabled;
    do {
      dirty = false;
      cursor = 0;
      pending = [];
      value = exports.useQuitConfirm(enabled);
      pending.forEach((fn) => fn());
    } while (dirty);
    return value;
  };

  render();
  return {
    render,
    fire(ms) {
      listener?.(ms);
      if (dirty) render();
    },
    flushTimers() {
      for (const [id, timer] of [...timers.entries()]) {
        timers.delete(id);
        timer.cb();
      }
      if (dirty) render();
    },
    finishListen() {
      resolveListen?.();
    },
    unmount() {
      for (const slot of slots) slot?.cleanup?.();
    },
    get value() {
      return value;
    },
    get timerCount() {
      return timers.size;
    },
    get unlistened() {
      return unlistened;
    },
  };
}

test("quit confirmation timing clamps malformed durations and provides both locales", () => {
  assert.equal(APP_QUIT_CONFIRM_EVENT, "app-quit-confirm");
  assert.equal(DEFAULT_QUIT_CONFIRM_MS, 1500);
  assert.equal(clampQuitConfirmDuration(1500), 1500);
  assert.equal(clampQuitConfirmDuration(100), 300);
  assert.equal(clampQuitConfirmDuration(99_999), 5000);
  assert.equal(clampQuitConfirmDuration(undefined), DEFAULT_QUIT_CONFIRM_MS);
  assert.equal(clampQuitConfirmDuration("bad"), DEFAULT_QUIT_CONFIRM_MS);
  assert.ok(zhCN.quitConfirmHint.includes("⌘Q"));
  assert.ok(en.quitConfirmHint.includes("⌘Q"));
});

test("useQuitConfirm shows for the event duration, resets on repeat prompt, and cleans up early unmount", async () => {
  const hook = mountUseQuitConfirm(true);
  assert.equal(hook.value, false);

  hook.fire(1500);
  assert.equal(hook.value, true);
  assert.equal(hook.timerCount, 1);

  hook.fire(1500);
  assert.equal(hook.value, true);
  assert.equal(hook.timerCount, 1);

  hook.flushTimers();
  assert.equal(hook.value, false);
  assert.equal(hook.timerCount, 0);

  hook.unmount();
  hook.finishListen();
  await Promise.resolve();
  assert.equal(hook.unlistened, 1);
});
