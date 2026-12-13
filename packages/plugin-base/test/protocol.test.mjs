import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { CTX_MEMBERS, EXPERIMENTAL_MODULES, EXTENSION_POINTS, INJECTABLE, SHARED_MODULES } from "@fuyu/plugin-base/protocol";

const shimsDir = fileURLToPath(new URL("../src/client/shims/", import.meta.url));
test("SHARED_MODULES names react, react/jsx-runtime and the UI kit", () => {
  assert.deepEqual(Object.keys(SHARED_MODULES).sort(), ["fuyu-plugin/ui", "react", "react/jsx-runtime"].sort());
  assert.deepEqual(EXPERIMENTAL_MODULES, {}, "ui/v1 graduated on 2026-12-04");
});

test("the UI kit shim hands a plugin window every component the app shares", async () => {
  const ui = await import("../src/client/ui.mjs");
  globalThis.__FUYU_SHARED__ = { ...globalThis.__FUYU_SHARED__, ui };
  const shim = await import("../src/client/shims/ui.js");
  const exported = [...ui.UI_COMPONENTS, ...ui.UI_HOOKS, ...ui.UI_ERRORS];
  const lists = (name) => name !== "UI_COMPONENTS" && name !== "UI_HOOKS" && name !== "UI_ERRORS";
  assert.deepEqual(Object.keys(shim).filter(lists).sort(), [...exported].sort());
  assert.deepEqual(Object.keys(ui).filter((name) => lists(name) && name !== "installPortal").sort(), [...exported].sort());
  assert.equal(shim.installPortal, undefined);
  for (const name of exported) assert.equal(shim[name], ui[name], name);
});

test("every shared module path is a shim file under __shared/", () => {
  const files = readdirSync(shimsDir).sort();
  const paths = Object.values(SHARED_MODULES);
  for (const path of paths) assert.match(path, /^__shared\/[a-z0-9-]+\.js$/);
  assert.deepEqual(paths.map((path) => path.slice("__shared/".length)).sort(), files);
});

test("CTX_MEMBERS is exactly what the host lets a plugin inject besides services", () => {
  const srcDir = fileURLToPath(new URL("../src/", import.meta.url));
  const files = readdirSync(srcDir, { recursive: true }).filter((file) => String(file).endsWith(".mjs")).map((file) => readFileSync(join(srcDir, String(file)), "utf8"));
  const found = (pattern) => new Set(files.flatMap((text) => [...text.matchAll(pattern)].map((match) => match[1])));
  const accessors = found(/installInjectableAccessor\(ctx, "([a-z]+)"/g);
  const services = found(/super\(ctx, "([a-z]+)"/g);
  for (const name of accessors) assert.ok(CTX_MEMBERS.includes(name), `${name} is injectable but missing from CTX_MEMBERS`);
  for (const name of CTX_MEMBERS) assert.ok(accessors.has(name) || services.has(name), `${name} is in CTX_MEMBERS but the host never provides it`);
  assert.deepEqual([...INJECTABLE], [...CTX_MEMBERS, ...EXTENSION_POINTS]);
  assert.equal(new Set(INJECTABLE).size, INJECTABLE.length);
});
