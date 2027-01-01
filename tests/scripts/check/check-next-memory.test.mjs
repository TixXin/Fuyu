import assert from "node:assert/strict";
import test from "node:test";
import { codeOnly, findAll, findIn, judge, productionCode } from "../../../scripts/check/check-next-memory.mjs";

const rulesIn = (source) => findIn(productionCode(source).code).map(({ rule, line }) => `${rule}:${line}`);

test("a runtime needs a worker count", () => {
  assert.deepEqual(rulesIn("let a = tokio::runtime::Runtime::new()?;"), ["runtime-threads:1"]);
  assert.deepEqual(rulesIn("let a = Builder::new_multi_thread()\n  .enable_all()\n  .build()?;\nother.worker_threads(1);"), ["runtime-threads:1"]);
  assert.deepEqual(rulesIn("let a = Builder::new_multi_thread()\n  .thread_name(name(1))\n  .worker_threads(1)\n  .build()?;"), []);
  assert.deepEqual(rulesIn("run(|| Builder::new_multi_thread().worker_threads(1).build());\nBuilder::new_current_thread().build();"), []);
});

test("unbounded channels are found however they are written, but not their definitions or bounded ones", () => {
  assert.deepEqual(rulesIn("let a = unbounded();\nlet b = mpsc::unbounded_channel::<Vec<(u8, u8)>>();\nlet c = unbounded::<Work>();"), ["unbounded:1", "unbounded:2", "unbounded:3"]);
  assert.deepEqual(rulesIn("use futures::channel::mpsc::unbounded;\nfn unbounded() {}\nsend.unbounded_send(1);\nlet a = mpsc::channel(8);"), []);
});

test("only containers that live as long as the process are found", () => {
  const source = `static A: Mutex<Vec<u8>> = Mutex::new(Vec::new());
thread_local! { static B: RefCell<HashMap<u8, u8>> = RefCell::default(); }
fn f() { static C: OnceLock<BTreeMap<u8, u8>> = OnceLock::new(); }
static NAMES: &[&str] = &["Vec"];
static D: LazyLock<Regex> = LazyLock::new(|| { let v: Vec<u8> = Vec::new(); make(v) });
struct Held<'a> { all: &'static Vec<u8>, one: OnceLock<Vec<&'a u8>> }`;
  assert.deepEqual(rulesIn(source), ["global-growth:1", "global-growth:2", "global-growth:3"]);
});

test("comments, strings and test-only code do not count, and lines stay in place", () => {
  assert.equal(codeOnly("a('\"', 'b', \"x \\\" unbounded()\", r#\"unbounded()\"#) // unbounded()\nb").split("\n").length, 2);
  const source = `// unbounded()
const TEXT: &str = "unbounded()";
#[cfg(test)]
fn pair<A, B>(a: A, b: B) { unbounded(); }
struct S { #[cfg(test)] extra: Vec<u8>, kept: u8 }
#[cfg(all(test, windows))]
#[allow(dead_code)]
mod tests { fn a() { let q = '"'; unbounded(); } }
#[cfg(not(test))]
fn kept() { unbounded(); }
#[cfg(any(test, windows))]
fn both() { unbounded(); }`;
  assert.deepEqual(rulesIn(source), ["unbounded:10", "unbounded:12"]);
});

test("files that only a test build reads are left out", () => {
  const source = "fn a() { unbounded(); }";
  const found = findAll([
    { path: "a/src/lib.rs", source: "#[cfg(test)]\nmod fake;\nmod real;" },
    { path: "a/src/fake.rs", source },
    { path: "a/src/fake/deep.rs", source },
    { path: "a/src/real.rs", source: `${source}\n#[cfg(test)]\n#[path = "odd/place.rs"]\nmod checks;` },
    { path: "a/src/odd/place.rs", source },
    { path: "a/src/real/tests.rs", source },
    { path: "a/src/whole.rs", source: `#![cfg(test)]\n${source}` },
  ]);
  assert.deepEqual(found.map(({ file, line }) => `${file}:${line}`), ["a/src/real.rs:1"]);
});

test("the allowlist needs reasons, and entries that no longer match must go", () => {
  const found = [{ file: "a.rs", rule: "unbounded", line: 3 }, { file: "a.rs", rule: "unbounded", line: 9 }];
  const entry = { file: "a.rs", rule: "unbounded", reason: "one per click" };
  assert.deepEqual(judge(found, [{ ...entry, count: 2 }]), []);
  assert.equal(judge(found, []).length, 2);
  assert.match(judge(found, [entry])[0], /只许 1 处，现在 2 处/);
  assert.match(judge(found.slice(1), [{ ...entry, count: 2 }])[0], /只剩 1 处/);
  assert.match(judge([], [entry])[0], /删掉这一条/);
  assert.match(judge(found.slice(1), [{ ...entry, reason: " " }])[0], /reason/);
  assert.match(judge([], [{ ...entry, rule: "odd" }])[0], /rule/);
  assert.match(judge(found.slice(1), [entry, entry])[0], /写重了/);
});
