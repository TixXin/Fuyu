import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { check, compare, findIslandSends } from "../../../scripts/check/check-island-events.mjs";
import { rustSourceRoots } from "../../../scripts/check/rust-roots.mjs";

const repo = fileURLToPath(new URL("../../../", import.meta.url));
const sends = (path, source) => findIslandSends(path, source).direct;

const sources = (root, extensions) =>
  readdirSync(join(repo, root), { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && extensions.some((end) => entry.name.endsWith(end)))
    .map((entry) => join(entry.parentPath, entry.name))
    .map((full) => [relative(repo, full).split(sep).join("/"), full])
    .filter(([path]) => !path.split("/").some((part) => part === "dist" || part === "target"))
    .map(([path, full]) => [path, readFileSync(full, "utf8")]);

const constants = (text, pattern) => new Map([...text.matchAll(pattern)].map(([, name, value]) => [name, value]));
const RUST_CONSTANT = /\bconst\s+(\w+)\s*:\s*&str\s*=\s*"([^"]+)"/g;
const UI_CONSTANT = /\bconst\s+([A-Z_]+)\s*=\s*"([^"]+)"/g;

function entryEvents() {
  const events = new Set();
  const rust = rustSourceRoots(repo).flatMap((root) => sources(root, [".rs"]));
  const inner = (path) => path.replace(/^src\/desktop\/tauri\/(?:crates\/[^/]+\/)?src\//, "");
  const folder = (path) => inner(path).slice(0, Math.max(0, inner(path).lastIndexOf("/")));
  for (const [path, text] of rust) {
    const local = constants(rust.filter(([other]) => inner(other) === inner(path)).map(([, source]) => source).join("\n"), RUST_CONSTANT);
    const beside = constants(rust.filter(([other]) => folder(other) === folder(path)).map(([, source]) => source).join("\n"), RUST_CONSTANT);
    for (const [, name] of text.matchAll(/\bentry::open\(\s*[^,]+,\s*[\w:]+\s*,\s*(\w+)\s*,/g)) {
      const from = new RegExp(`\\buse\\s+(?:crate|fuyu_\\w+)::([\\w:]+)::(?:${name}\\b|\\{[^}]*\\b${name}\\b[^}]*\\})`).exec(text)?.[1].replaceAll("::", "/");
      const source = rust.filter(([other]) => inner(other) === `${from}.rs` || inner(other) === `${from}/mod.rs`);
      const imported = constants(source.map(([, body]) => body).join("\n"), RUST_CONSTANT);
      const named = local.get(name) ?? (name === name.toUpperCase() ? (beside.get(name) ?? imported.get(name)) : undefined);
      const values = named ? [named] : [...local].filter(([key]) => key.endsWith("OPENED_EVENT")).map(([, value]) => value);
      assert.notEqual(values.length, 0, `${path}: cannot tell which event ${name} is`);
      values.forEach((value) => events.add(value));
    }
  }
  return events;
}

function listened(files, call) {
  const known = constants(files.map(([, text]) => text).join("\n"), UI_CONSTANT);
  const pattern = new RegExp(`\\b${call}\\s*(?:<[^()]*?>)?\\(\\s*(?:"([^"]+)"|([A-Z_]+))`, "g");
  return new Set(files.flatMap(([, text]) => [...text.matchAll(pattern)].map(([, literal, name]) => literal ?? known.get(name))));
}

test("a send that names the island window is found however it is written", () => {
  assert.equal(sends("timer/mod.rs", "app.emit_to(crate::island::WINDOW_LABEL, EVENT, ());"), 1);
  assert.equal(sends("timer/mod.rs", 'app.emit_to(\n    "main",\n    EVENT,\n    (),\n);'), 1);
  assert.equal(sends("caps_lock/mod.rs", "use crate::island::WINDOW_LABEL;\napp.emit_to(WINDOW_LABEL, E, ());"), 1);
  assert.equal(sends("kernel/shell.rs", "use crate::{island::WINDOW_LABEL as ISLAND, x};\nsend(Target::Window(ISLAND), E, v);"), 1);
  assert.equal(sends("island/outside_click.rs", "use super::{main_window, WINDOW_LABEL};\napp.emit_to(WINDOW_LABEL, E, ());"), 1);
  assert.equal(sends("island/mod.rs", "app.emit_to(WINDOW_LABEL, E, ());"), 1);
});

test("another window with its own label is left alone", () => {
  assert.equal(sends("tray_menu/mod.rs", "app.emit_to(WINDOW_LABEL, STATE_EVENT, &next);"), 0);
  assert.equal(sends("island/drag_grid_window.rs", "window.emit_to(WINDOW_LABEL, STATE_EVENT, state);"), 0);
  assert.equal(sends("plugin_kernel/a.rs", "app.emit_to(crate::settings_window::WINDOW_LABEL, E, ());"), 0);
});

test("new sends and stale allowlist entries are both reported", () => {
  const found = { "a.rs": { direct: 1, pushes: 0 }, "b.rs": { direct: 0, pushes: 2 } };
  assert.equal(compare(found, {}).length, 2);
  assert.deepEqual(compare(found, { direct: { "a.rs": "why" }, pushes: { "b.rs": "why" } }), []);
  assert.equal(compare(found, { direct: { "a.rs": "why", "c.rs": "why" }, pushes: { "b.rs": " " } }).length, 2);
});

test("the Rust tree sends to the island only through the entry or a listed exception", () => {
  assert.deepEqual(check(repo), []);
});

test("every entry the backend opens on the island is listened for through the waiting queue", () => {
  const events = entryEvents();
  const ui = sources("src/desktop/ui", [".ts", ".tsx"]);
  const queued = listened(ui, "listenIslandEntry");
  const plain = listened(ui, "listen");
  assert.ok(events.size >= 12);
  for (const event of events) {
    assert.ok(queued.has(event), `${event} has no listenIslandEntry listener`);
    assert.ok(!plain.has(event), `${event} is also listened for without the queue`);
  }
});
