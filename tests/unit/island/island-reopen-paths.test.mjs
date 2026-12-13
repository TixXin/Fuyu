import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const source = readFileSync(new URL("../../../src/desktop/tauri/src/island/mod.rs", import.meta.url), "utf8").replaceAll("\r\n", "\n");

function body(name) {
  const start = source.indexOf(`fn ${name}(app: &AppHandle)`);
  assert.notEqual(start, -1, `${name} is missing`);
  return source.slice(start, source.indexOf("\n}\n", start));
}

test("every way to show the island opens its window when it is closed", () => {
  for (const name of ["show_island", "show_island_without_focus", "reveal_for_shortcut", "prepare_for_shortcut"]) {
    assert.match(body(name), /if main_window\(app\)\.is_err\(\) \{\s+lifecycle::open_later\(app,/, name);
  }
});

test("a page that reports ready after its window closed does not bring the island back", () => {
  assert.doesNotMatch(body("show_window_without_focus"), /open_later/);
  const ready = source.slice(source.indexOf("pub fn show_ready_island("));
  assert.match(ready.slice(0, ready.indexOf("\n}\n")), /show_window_without_focus\(&app\)/);
});
