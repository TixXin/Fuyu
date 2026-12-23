import assert from "node:assert/strict";
import { dirname, join, sep } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { findWindowCommands, idOf, loadModules, moduleTree } from "../../../scripts/check/check-window-commands.mjs";

const BUILD = 'fn build(app: &AppHandle) { WebviewWindowBuilder::new(app, "a", url()).build(); }';

function chains(files, crates = [["fuyu", "lib.rs"]]) {
  const read = (file) => files[file.split(sep).join("/")] ?? null;
  const modules = crates.flatMap(([name, root]) => moduleTree(name, root, read));
  return findWindowCommands(modules).map(({ chain }) => chain.map(idOf).join(" > "));
}

test("a synchronous command that builds a window is found, directly and through other files", () => {
  assert.deepEqual(chains({ "lib.rs": `#[tauri::command]\npub fn open(app: AppHandle) { WebviewWindowBuilder::from_config(&app, &config).build(); }` }), ["open"]);
  assert.deepEqual(
    chains({
      "lib.rs": "mod panel;\nmod windows;",
      "panel/mod.rs": "mod parts;\nuse crate::windows::{self, reveal as bring};\n#[tauri::command]\npub fn first(app: AppHandle) -> Result<(), String> { parts::show(&app) }\n#[tauri::command]\npub(crate) fn second(app: AppHandle) { bring(&app); }\n#[tauri::command]\nfn third(app: AppHandle) { windows::reveal(&app) }",
      "panel/parts.rs": "pub(super) fn show(app: &AppHandle) -> Result<(), String> { super::super::windows::reveal(app) }",
      "windows.rs": `pub fn reveal(app: &AppHandle) { app.get().map_or_else(|| build(app), |window| window); }\n${BUILD}`,
    }),
    ["panel::first > panel::parts::show > windows::reveal > windows::build", "panel::second > windows::reveal > windows::build", "panel::third > windows::reveal > windows::build"],
  );
});

test("asynchronous commands and work handed to another thread are fine", () => {
  const files = (command) => ({ "lib.rs": `${command}\n${BUILD}` });
  for (const command of [
    "#[tauri::command]\npub async fn open(app: AppHandle) { build(&app); }",
    "#[tauri::command(async)]\npub fn open(app: AppHandle) { build(&app); }",
    "#[tauri::command]\npub fn open(app: AppHandle) { thread::spawn(move || build(&app)); }",
    "#[tauri::command]\npub fn open(app: AppHandle) { tauri::async_runtime::spawn_blocking(move || { build(&app); }); }",
    '#[tauri::command]\npub fn open(app: AppHandle) { thread::Builder::new().name("x".into()).spawn(move || build(&app)); }',
    "pub fn open(app: AppHandle) { build(&app); }",
    '#[tauri::command]\npub fn open(app: AppHandle) { log("build(app)"); // build(&app)\n }',
  ]) {
    assert.deepEqual(chains(files(command)), [], command);
  }
});

test("run_on_main_thread does not help, because a synchronous command is already on the main thread", () => {
  assert.deepEqual(chains({ "lib.rs": `#[tauri::command]\npub fn open(app: AppHandle) { app.run_on_main_thread(move || build(&handle)); }\n${BUILD}` }), ["open > build"]);
});

test("another thread does not help when the command waits for it", () => {
  for (const body of [
    "thread::spawn(move || build(&app)).join().unwrap();",
    "let (done, ready) = mpsc::channel(); thread::spawn(move || { build(&app); done.send(()) }); ready.recv().unwrap();",
    "let task = tauri::async_runtime::spawn_blocking(move || build(&app)); ready.recv_timeout(LIMIT);",
    "thread::scope(|scope| { scope.spawn(|| build(&app)); });",
    "tauri::async_runtime::block_on(async { build(&app) });",
  ]) {
    assert.deepEqual(chains({ "lib.rs": `#[command]\npub fn open(app: AppHandle) { ${body} }\n${BUILD}` }), ["open > build"], body);
  }
  const joinsAPath = 'let file = dir.join("a"); thread::spawn(move || build(&app)); dir.join("b");';
  assert.deepEqual(chains({ "lib.rs": `#[tauri::command]\npub fn open(app: AppHandle) { ${joinsAPath} }\n${BUILD}` }), []);
});

test("calls through a trait and into another crate are followed", () => {
  assert.deepEqual(
    chains(
      {
        "lib.rs": `use kernel::Host;\n#[tauri::command]\npub fn act() { kernel::act(); }\nstruct Shell;\nimpl Host for Shell { fn open_settings(&self) { build(&self.0) } }\n${BUILD}`,
        "kernel/lib.rs": "pub trait Host: Send { fn open_settings(&self); }\nfn host() -> &'static dyn Host { &HOST }\npub fn act() { host().open_settings(); }",
      },
      [["fuyu", "lib.rs"], ["kernel", "kernel/lib.rs"]],
    ),
    ["act > act > Shell::open_settings > build"],
  );
});

test("code that only exists in tests is left out", () => {
  assert.deepEqual(chains({ "lib.rs": `#[cfg(test)]\nmod tests { #[tauri::command]\nfn open(app: AppHandle) { build(&app); }\n${BUILD} }` }), []);
});

test("no synchronous command in Fuyu creates a window", () => {
  const modules = loadModules(join(dirname(fileURLToPath(import.meta.url)), "../../.."));
  const translation = modules.find((module) => module.path.join("::") === "fuyu::translation::background");
  assert.match(translation?.code ?? "", /\bWebviewWindowBuilder\b/, "the Rust sources were read");
  assert.deepEqual(findWindowCommands(modules).map(({ chain }) => chain.map(idOf).join(" > ")), []);
});
