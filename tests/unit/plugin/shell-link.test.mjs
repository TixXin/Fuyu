import assert from "node:assert/strict";
import test from "node:test";
import { setShellOpen, setShellPlugins, shellLink, subscribeShellLink, waitsForPlugin } from "../../../src/desktop/ui/features/plugin-kernel/shellLink.ts";

test("a plugin window waits until the host is connected and says its plugin runs", () => {
  assert.equal(waitsForPlugin(shellLink(), "@ann/demo"), true);
  setShellOpen(true);
  setShellPlugins([{ id: "@ann/demo", state: "loading" }]);
  assert.equal(waitsForPlugin(shellLink(), "@ann/demo"), true);
  setShellPlugins([{ id: "@ann/demo", state: "running" }, { id: "@ben/card", state: "loading" }]);
  assert.equal(waitsForPlugin(shellLink(), "@ann/demo"), false);
  assert.equal(waitsForPlugin(shellLink(), "@ben/card"), true);
});

test("after the host goes away its last word about a plugin no longer counts", () => {
  setShellOpen(true);
  setShellPlugins([{ id: "@ann/demo", state: "running" }]);
  setShellOpen(false);
  setShellOpen(true);
  assert.equal(waitsForPlugin(shellLink(), "@ann/demo"), true);
});

test("the window only redraws when what the host says changes", () => {
  setShellOpen(true);
  setShellPlugins([{ id: "@ann/demo", state: "loading" }]);
  let told = 0;
  const off = subscribeShellLink(() => (told += 1));
  setShellOpen(true);
  setShellPlugins([{ id: "@ann/demo", state: "loading" }]);
  assert.equal(told, 0);
  setShellPlugins([{ id: "@ann/demo", state: "running" }]);
  assert.equal(told, 1);
  off();
  setShellOpen(false);
  assert.equal(told, 1);
});
