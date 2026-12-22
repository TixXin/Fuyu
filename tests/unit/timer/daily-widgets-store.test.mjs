import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import * as dailyFormat from "../../../src/desktop/ui/features/daily-widgets/dailyFormat.ts";
import * as days from "../../../src/desktop/ui/features/daily-widgets/days.ts";
import * as pomodoroRound from "../../../src/desktop/ui/features/daily-widgets/pomodoroRound.ts";

const KEY = "fuyu-daily-widgets";
const compiled = (path) =>
  ts.transpileModule(readFileSync(new URL(`../../../src/desktop/ui/${path}`, import.meta.url), "utf8"), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
  }).outputText;
const STORE_JS = compiled("features/daily-widgets/store.ts");
const FOLLOWED_JS = compiled("lib/followedStore.ts");

function openWindows() {
  let stored = null;
  const windows = [];
  return () => {
    const listeners = new Set();
    const self = { listeners };
    windows.push(self);
    const exports = {};
    const window = {
      addEventListener: (type, listener) => type === "storage" && listeners.add(listener),
      removeEventListener: (type, listener) => listeners.delete(listener),
    };
    const followed = {};
    runInNewContext(FOLLOWED_JS, { exports: followed, window });
    runInNewContext(STORE_JS, {
      exports,
      Date,
      window,
      require: (specifier) => {
        if (specifier === "./days.ts") return days;
        if (specifier === "./pomodoroRound.ts") return pomodoroRound;
        if (specifier === "./storage.ts") {
          return {
            DAILY_WIDGETS_KEY: KEY,
            KEEP_DAILY_DAYS: 70,
            readDaily: () => dailyFormat.parseDaily(JSON.parse(stored)),
            writeDaily: (data, oldest) => {
              stored = JSON.stringify(dailyFormat.serializeDaily(data, oldest));
              for (const other of windows) if (other !== self) for (const listener of [...other.listeners]) listener({ key: KEY });
            },
          };
        }
        return specifier.endsWith("/followedStore.ts") || specifier.endsWith("/followedStore") ? followed : {};
      },
    });
    return exports;
  };
}

test("a window whose daily widgets are not showing does not write over what another window saved", () => {
  const open = openWindows();
  const island = open();
  const desktop = open();
  assert.equal(island.currentDaily().note, "");
  desktop.setNote("written on the desktop");
  island.addCup("2026-12-22", 1);
  assert.equal(desktop.currentDaily().note, "written on the desktop");
  assert.deepEqual({ ...desktop.currentDaily().water }, { "2026-12-22": 1 });
});
