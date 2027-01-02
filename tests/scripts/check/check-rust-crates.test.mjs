import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { edgeProblem, expectedName, lockProblems, nodeKitProblems, NSH_OF_PROTOCOL, ON_CLICK_ALLOWED, packageProblems, pageNshProblem, sourceProblems, wasmProblems } from "../../../scripts/check/check-rust-crates.mjs";

test("package names follow the folder, and the command line keeps clear of the old fuyu-cli", () => {
  assert.equal(expectedName("plugins/system-indicators"), "system-indicators");
  assert.equal(expectedName("app/system/net"), "app-system-net");
  assert.equal(expectedName("app/fuyu"), "app-fuyu");
  assert.equal(expectedName("sdk/contracts/media"), "fuyu-contracts-media");
  assert.equal(expectedName("sdk/cli"), "fuyu-command");
});

test("a new NSH comes with a new protocol, and the contract names the one that is locked", () => {
  const given = (nsh, told, protocol) => ({
    manifest: { dependencies: { serde: "1", "nsh-core": { version: `=${nsh}` } }, target: { "cfg(windows)": { dependencies: { "nsh-platform-windows": { version: `=${nsh}` } } } } },
    talk: `pub const PROTOCOL: u32 = ${protocol};`,
    contract: `pub const OLDEST_PAGE_NSH: &str = "0.1.0";\npub const PAGE_NSH: &str = "${told}";`,
  });
  const now = NSH_OF_PROTOCOL[1];
  assert.equal(pageNshProblem(given(now, now, 1)), null);
  assert.match(pageNshProblem(given("9.9.9", now, 1)), /两处要一样/);
  assert.match(pageNshProblem(given("9.9.9", "9.9.9", 1)), /PROTOCOL/);
});

test("references only go the allowed way", () => {
  for (const [from, to] of [
    ["sdk/plugin", "sdk/api"], ["plugins/todos", "sdk/plugin"], ["app/fuyu", "app/shell/ui"], ["app/kernel", "sdk/api"],
    ["app/shell/ui", "app/render"], ["app/shell/ui", "app/shell/core"], ["app/shell/native", "app/system/desktop"], ["app/render", "app/kit"],
    ["app/system/machine", "app/system/base"], ["app/system/capture", "app/system/sound"], ["app/system/all", "app/system/net"], ["app/market", "app/kernel"],
  ]) assert.equal(edgeProblem(from, to), null, `${from} -> ${to}`);
  for (const [from, to] of [
    ["sdk/api", "plugins/todos"], ["plugins/todos", "plugins/timer"], ["plugins/todos", "app/kernel"], ["app/kernel", "app/market"],
    ["app/kit", "sdk/view"], ["app/render", "app/kernel"], ["app/market", "app/fuyu"], ["app/shell/ui", "plugins/todos"],
    ["app/system/base", "app/system/machine"], ["app/system/net", "app/system/data"], ["app/system/data", "app/kernel"], ["app/sandbox", "app/system/base"],
  ]) assert.notEqual(edgeProblem(from, to), null, `${from} -> ${to}`);
});

const found = (dir, name, extra = {}) => ({ dir: `src/fuyu/${dir}`, name, manifest: { package: { name }, ...extra }, inherited: {}, deps: [] });

test("GPUI, old packages and unlicensed SDK crates are refused", () => {
  const sandbox = found("app/sandbox", "app-sandbox");
  sandbox.deps = [{ name: "gpui", path: null }];
  const api = found("sdk/api", "fuyu-api");
  const problems = packageProblems([sandbox, api, found("plugins/plugin-base", "plugin-base", { lints: { workspace: true } })], ["plugin-base"]).join("\n");
  assert.match(problems, /app\/sandbox.*GPUI/);
  assert.match(problems, /要是 MIT/);
  assert.match(problems, /旧版已经有叫 plugin-base/);
});

test("the upper lock file stays free of GPUI and the SDK resolves the same in both", () => {
  const lock = (serde, ...more) => ({ package: [{ name: "fuyu-api", version: "0.1.0", dependencies: ["serde"] }, { name: "serde", version: serde }, ...more] });
  assert.deepEqual(lockProblems(["fuyu-api"], lock("1.0.1"), lock("1.0.1")), []);
  assert.match(lockProblems(["fuyu-api"], lock("1.0.1"), lock("1.0.2"))[0], /版本不一样/);
  assert.match(lockProblems([], lock("1.0.1", { name: "gpui", version: "0.3.0" }), lock("1.0.1"))[0], /gpui/);
});

test("new code does not reach into the old tree, name a plugin in the app, or use unsafe in a plugin", () => {
  const options = { packageDir: "src/fuyu/app/kit", plugins: ["todos"] };
  const check = (file, text) => sourceProblems(file, text, options);
  assert.match(check("src/fuyu/app/kit/src/lib.rs", 'const A: &str = include_str!("../../../../desktop/ui/a.json");')[0], /src\/desktop\/ui\/a\.json/);
  assert.match(check("src/fuyu/app/kit/src/lib.rs", 'concat!(env!("CARGO_MANIFEST_DIR"), "/../../../desktop/tauri/icon.png")')[0], /不许引用/);
  assert.deepEqual(check("src/fuyu/app/kit/src/lib.rs", 'include_str!("../../../../../docs/releases/v0.4.2.md")'), []);
  assert.deepEqual(check("src/fuyu/app/kit/src/lib.rs", 'let attack = "../../etc/passwd";'), []);
  assert.match(check("src/fuyu/app/kernel/src/lib.rs", 'start("@fuyu/todos");')[0], /插件名/);
  assert.deepEqual(check("src/fuyu/app/packaging/defaults.rs", 'start("@fuyu/todos");'), []);
  assert.match(check("src/fuyu/plugins/todos/src/lib.rs", "unsafe { go() }")[0], /unsafe/);
  assert.match(check("src/fuyu/app/kit/src/lib.rs", "unsafe { go() }")[0], /win\.rs/);
  assert.match(check("src/fuyu/app/shell/native/src/mac/screens.rs", "name(screen.CGDirectDisplayID())")[0], /macOS 15/);
  assert.deepEqual(check("src/fuyu/app/shell/native/src/mac/screens.rs", "fn CGMainDisplayID() -> CGDirectDisplayID;"), []);
  for (const file of ["kit/src/win.rs", "kit/src/mac/window.rs", "kit/src/tests.rs", "system/input/src/wheel.rs"]) assert.deepEqual(check(`src/fuyu/app/${file}`, "unsafe { go() }"), []);
  assert.deepEqual(check("src/fuyu/app/kit/src/code.rs", 'const WORDS: &str = "type unsafe use";'), []);
  assert.match(check("src/fuyu/app/system/input/src/wheel.rs", "go();")[0], /UNSAFE_LEFT/);
  assert.match(check("src/fuyu/app/render/src/lib.rs", "let c = rgb(0xff0000);")[0], /颜色/);
});

test("direct on_click outside app/kit is refused except for the allowlist, tests, and uncompiled goods.rs", () => {
  const options = { packageDir: "src/fuyu/app/shell/ui", plugins: [] };
  const check = (file, text) => sourceProblems(file, text, options);
  assert.match(check("src/fuyu/app/shell/ui/src/tabs.rs", "div().on_click(|_, _, _| {})")[0], /on_activate/);
  assert.match(check("src/fuyu/app/shell/settings/src/fresh/home/samples.rs", "div().on_click(|_, _, _| {})")[0], /on_activate/);
  assert.match(check("src/fuyu/app/render/src/lib.rs", "div().on_click(|_, _, _| {})")[0], /on_activate/);
  assert.deepEqual(check("src/fuyu/app/kit/src/button/mod.rs", "div().on_click(|_, _, _| {})"), []);
  assert.deepEqual(check("src/fuyu/app/shell/ui/src/board/tests/mod.rs", "div().on_click(|_, _, _| {})"), []);
  assert.deepEqual(check("src/fuyu/app/shell/ui/src/tabs.rs", "fn a() {}\n#[cfg(test)]\nmod tests { fn b() { div().on_click(|_, _, _| {}); } }"), []);
  assert.match(check("src/fuyu/app/shell/ui/src/tabs.rs", "fn a() {\n  #[cfg(test)]\n  count();\n  div().on_click(|_, _, _| {});\n}")[0], /on_activate/);
  assert.deepEqual(check("src/fuyu/app/shell/settings/src/fresh/market/goods.rs", "div().on_click(|_, _, _| {})"), []);
  const one = "div().on_click(|_, _, _| {})";
  assert.equal(ON_CLICK_ALLOWED["app/shell/ui/src/panel.rs"], 1);
  assert.deepEqual(check("src/fuyu/app/shell/ui/src/panel.rs", one), []);
  assert.match(check("src/fuyu/app/shell/ui/src/panel.rs", `${one}\n${one}`)[0], /on_activate/);
  assert.match(check("src/fuyu/app/shell/ui/src/panel.rs", "div()")[0], /ON_CLICK_ALLOWED/);
});

test("a Node kit left behind by a changed contract is reported with the command that brings it up to date", (context) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-node-kit-"));
  context.after(() => rmSync(root, { recursive: true, force: true }));
  assert.deepEqual(nodeKitProblems(root), []);
  const scripts = join(root, "src/fuyu/sdk/node/scripts");
  mkdirSync(scripts, { recursive: true });
  writeFileSync(join(scripts, "generate.mjs"), 'throw Error("stale: names.json");');
  assert.match(nodeKitProblems(root)[0], /stale: names\.json.*重新生成：node src\/fuyu\/sdk\/node\/scripts\/generate\.mjs/);
  writeFileSync(join(scripts, "generate.mjs"), "");
  assert.deepEqual(nodeKitProblems(root), []);
});

test("a packaged plugin stays under 600 KB unless it is listed as a big one, never passes 1 MB, and nothing to measure fails", (context) => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-wasm-"));
  context.after(() => rmSync(dir, { recursive: true, force: true }));
  const put = (name, size) => {
    mkdirSync(join(dir, name), { recursive: true });
    writeFileSync(join(dir, name, "plugin.wasm"), Buffer.alloc(size));
  };
  assert.match(wasmProblems(dir)[0], /没量到/);
  assert.match(wasmProblems(join(dir, "absent"))[0], /没量到/);
  put("small-one", 600 * 1024);
  put("big-one", 600 * 1024 + 1);
  assert.deepEqual(wasmProblems(dir, ["big-one"]), []);
  assert.match(wasmProblems(dir)[0], /big-one.*BIG_PLUGINS/);
  put("big-one", 1024 * 1024 + 1);
  assert.match(wasmProblems(dir, ["big-one"])[0], /big-one.*超过 1048576$/);
});
