import assert from "node:assert/strict";
import test from "node:test";
import { compared, differences, listed, services } from "../../scripts/check/check-old-secrets.mjs";

test("the names of a list are read from the Rust test, however it is laid out", () => {
  const text = 'const OLD_SERVICES: [&str; 2] = [\n    "bark",\n    "sync",\n];\n';
  assert.deepEqual(listed(text, "OLD_SERVICES"), ["bark", "sync"]);
  assert.throws(() => listed(text, "OTHER"), /no list called OTHER/);
});

test("a service is taken from where the old code names one", () => {
  const text = [
    'const SERVICE: &str = "com.tixxin.fuyu.sync";',
    'Entry::new("com.tixxin.fuyu.bark", account)',
    'const PLUGIN_SERVICE: &str = "com.tixxin.fuyu.plugin.";',
    'let other = "com.tixxin.fuyu.window";',
  ].join("\n");
  assert.deepEqual(services(text), ["sync", "bark"]);
});

test("a name on only one side is said, whichever side", () => {
  assert.equal(differences("store", ["a", "b"], ["b", "c"]).length, 2);
  assert.deepEqual(differences("store", ["a", "a"], ["a"]), []);
});

test("a scoped plugin is compared only when the list names it", () => {
  assert.deepEqual(compared(["actions", "@fuyu/image-host", "@fuyu/mobile-bridge"], ["actions", "@fuyu/mobile-bridge"]), ["actions", "@fuyu/mobile-bridge"]);
});
