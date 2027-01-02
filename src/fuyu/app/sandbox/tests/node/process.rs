#[path = "local.rs"]
mod local;
#[path = "parent.rs"]
mod parent;

use std::{fs, sync::{Arc, atomic::Ordering}, time::Duration};

use app_kernel::{Ending, Fault, Hears, Launch, Refusal, Runner};
use fuyu_api::{Outbound, PluginRuntime, read_batch};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::{Bench, Ear, Heard, One, answer, fault, plugins};

const ECHO: &str = r#"
export default batch => batch.map(({ render }) => ({ done: { id: render.id, body: render.frame } }))
"#;
const ASK: &str = r#"[{"render":{"id":1,"frame":{}}}]"#;
const REPLY: &str = r#"[{"done":{"id":1,"body":{}}}]"#;

fn bench() -> Option<Bench> {
    let node = local::node()?;
    let bench = Bench::roomy();
    bench.sandbox.set_node_provider(move || Some(node.clone()));
    Some(bench)
}

impl Bench {
    async fn node(&self, plugin: &str, source: &str, memory_mb: u32) -> One {
        self.listen(self.folder.path(), plugin, source, memory_mb, None).await
    }

    async fn listen(
        &self,
        home: &std::path::Path,
        plugin: &str,
        source: &str,
        memory_mb: u32,
        receipts: Option<mpsc::UnboundedSender<Receipt>>,
    ) -> One {
        let file = self.files.fetch_add(1, Ordering::Relaxed);
        let folder = home.join(format!("插件 {file}"));
        fs::create_dir_all(&folder).unwrap();
        let code = folder.join("plugin.mjs");
        fs::write(&code, source).unwrap();
        let launch = Launch {
            runtime: PluginRuntime::Node,
            plugin: plugin.into(),
            code,
            data: home.join("data").join(plugin),
            memory_mb,
            official: false,
            tape: None,
        };
        let (send, heard) = mpsc::unbounded_channel();
        let (log, lines) = mpsc::unbounded_channel();
        let ear = Ear(send, log, None);
        let listener: Arc<dyn Hears> = match receipts {
            Some(receipts) => Arc::new(Delayed(ear, receipts)),
            None => Arc::new(ear),
        };
        let copy = match self.sandbox.launch(launch, listener).await {
            Ok(copy) => copy,
            Err(Refusal::Failed(why)) => panic!("Node launch failed: {why}"),
            Err(_) => panic!("Node was not ready"),
        };
        One { copy, heard, lines }
    }
}

type Receipt = Box<dyn FnOnce() + Send>;

struct Delayed(Ear, mpsc::UnboundedSender<Receipt>);

impl Hears for Delayed {
    fn answer(&self, bytes: Vec<u8>, last: bool) {
        self.0.answer(bytes, last);
    }

    fn answer_with_receipt(&self, bytes: Vec<u8>, last: bool, consumed: Receipt) {
        assert!(self.1.send(consumed).is_ok());
        self.answer(bytes, last);
    }

    fn log(&self, line: String) {
        self.0.log(line);
    }

    fn opened(&self, path: String) {
        self.0.opened(path);
    }

    fn ended(&self, ending: Ending) {
        self.0.ended(ending);
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn long_unicode_host_paths_use_a_short_working_directory() {
    use std::os::windows::ffi::OsStrExt;

    let Some(bench) = bench() else { return };
    let base = bench.folder.path();
    let width = base.as_os_str().encode_wide().count();
    let script = r#"
import { isAbsolute } from "node:path"
export default (_, push) => [{done:{id:1, body:process.cwd().length < 240 && isAbsolute(push.dataDir)}}]
"#;
    for boundary in [239_usize, 240, 241, 244] {
        let length = boundary.max(width + 4);
        let home = base.join(format!("路径 {}", "x".repeat(length - width - 4)));
        assert_eq!(home.as_os_str().encode_wide().count(), length);
        let mut one = bench.listen(&home, "@t/long", script, 64, None).await;
        assert_eq!(one.ask(ASK).await, answer(r#"[{"done":{"id":1,"body":true}}]"#));
        stop(&bench, "@t/long", &one).await;
    }
}

async fn stop(bench: &Bench, id: &str, one: &One) {
    one.copy.stop();
    tokio::time::timeout(Duration::from_secs(8), bench.sandbox.wait_stopped(id))
        .await.expect("Node Worker was not reaped");
}

#[tokio::test(flavor = "multi_thread")]
async fn async_results_wait_for_receipts_without_blocking_the_final_frame() {
    let Some(bench) = bench() else { return };
    let script = r#"
export default (_, push) => {
  for (let id = 1; id <= 3; id++) push([{done:{id, body:"x".repeat(3000000)}}])
}
"#;
    let (send, mut receipts) = mpsc::unbounded_channel();
    let mut one = bench.listen(bench.folder.path(), "@t/burst", script, 128, Some(send)).await;
    one.copy.turn(1, ASK.as_bytes().to_vec());
    let mut ids = Vec::new();
    let mut held = Vec::new();
    let mut ended = false;
    for _ in 0..4 {
        let Heard::Answer(bytes, last) = one.next().await else { panic!("worker stopped") };
        let receipt = receipts.try_recv().unwrap();
        if last {
            assert!(!ended);
            assert_eq!(bytes.as_slice(), b"[]");
            ended = true;
        } else {
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            ids.push(body[0]["done"]["id"].as_u64().unwrap());
        }
        held.push(receipt);
        if ended {
            for consumed in held.drain(..) {
                consumed();
            }
        }
    }
    assert!(ended);
    assert_eq!(ids, [1, 2, 3]);
    stop(&bench, "@t/burst", &one).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sdk_sql_reals_keep_their_type_in_answers_and_async_pushes() {
    let Some(bench) = bench() else { return };
    let sdk = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sdk/node/index.mjs");
    let script = r#"
import { pathToFileURL } from "node:url"
const { definePlugin, DbV1, stringifyWire } = await import(pathToFileURL(SDK).href)
export { stringifyWire }
export default definePlugin({
  initial: () => ({}),
  start(_, cx) {
    cx.provide(DbV1, {
      async query({params}, request) {
        if (params[0] !== 1n || params[1] !== 1 || params[4] !== 1.25) throw Error("SQL number type lost")
        const page = {columns:["i","f","b","n","tagged"], rows:[params]}
        request.part(page)
        await Promise.resolve()
        request.part(page)
      }
    })
  },
  act() {}, view() { return {text:{spans:[]}} }
})
"#.replace("SDK", &serde_json::to_string(&sdk).unwrap());
    let mut one = bench.node("@t/sql", &script, 64).await;
    let start = r#"[{"start":{"id":1,"protocol":1,"locale":"en","data_dir":"","settings":{},"utc_offset_min":0}}]"#;
    assert_eq!(one.ask(start).await, answer(r#"[{"done":{"id":1,"body":{"serves":["db/v1"]}}}]"#));
    let call = r#"[{"call":{"id":2,"caller":[],"service":"db/v1","method":"query","body":{"db":1,"params":[1,1.0,{"base64":"/w=="},null,{"f":"1.25e0"}]}}}]"#;
    one.copy.turn(1, call.as_bytes().to_vec());
    for last in [true, false] {
        let Heard::Answer(bytes, final_frame) = one.next().await else { panic!("missing query page") };
        assert_eq!(final_frame, last);
        let batch = read_batch::<Outbound>(&bytes);
        let Some(Ok(Outbound::Part { id: 2, body })) = batch.first() else {
            panic!("missing query page: {batch:?}");
        };
        let page: Value = serde_json::from_str(body.get()).unwrap();
        let row = &page["rows"][0];
        assert_eq!(row, &json!([1, {"f":"1e0"}, {"base64":"/w=="}, null, {"f":"1.25e0"}]));
        assert_eq!(row[0].as_i64(), Some(1));
        for (index, expected) in [(1, 1.0), (4, 1.25)] {
            let real = row[index]["f"].as_str().unwrap().parse::<f64>().unwrap();
            assert_eq!(real, expected);
        }
    }
    stop(&bench, "@t/sql", &one).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_loads_share_one_node_and_faults_stay_with_their_workers() {
    let Some(bench) = bench() else { return };
    let mut rust = bench.run("@t/wasm", plugins::ECHO).await;
    let (mut good, mut spin) = tokio::join!(
        bench.node("@t/good", ECHO, 64),
        bench.node("@t/spin", "export default () => { for (;;) {} }", 64)
    );
    let hosts = bench.sandbox.node_usage();
    assert_eq!(hosts.len(), 1);
    let pid = hosts[0].pid;
    spin.copy.turn(1, ASK.as_bytes().to_vec());
    assert_eq!(good.ask(ASK).await, answer(REPLY));
    assert_eq!(rust.ask("[7]").await, answer("[7]"));
    assert_eq!(fault(&spin.next().await), Some(Fault::Endless));
    for (code, why, budget) in [
        ("throw new Error('load')", Fault::Load, 64),
        ("export default () => { throw new Error('turn') }", Fault::Code, 64),
        ("export default () => [{state:{body:'x'.repeat(4194304)}}]", Fault::Oversize, 128),
        ("export default () => { const a = []; for (;;) a.push(new Array(131072).fill(a)) }",
            Fault::Memory, 24),
    ] {
        let mut bad = bench.node("@t/bad", code, budget).await;
        let heard = bad.ask(ASK).await;
        assert_eq!(fault(&heard), Some(why), "{heard:?}");
        assert_eq!(good.ask(ASK).await, answer(REPLY));
        assert_eq!(bench.sandbox.node_usage()[0].pid, pid);
        assert_eq!(rust.ask("[8]").await, answer("[8]"));
    }
    stop(&bench, "@t/good", &good).await;
    assert!(bench.sandbox.node_usage().is_empty());
    assert_eq!(rust.ask("[9]").await, answer("[9]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn promises_end_the_turn_before_the_result_and_keep_all_id_bits() {
    let Some(bench) = bench() else { return };
    let source = r#"
let complete
export default {
  turn([message], push) {
    if (message.call) {
      const { id, body } = message.call
      if (typeof id !== "bigint") throw new Error("lost precision")
      push([{call:{id, service:"test/v1", method:"get", body, budget_ms:3000}}])
      return new Promise(resolve => { complete = resolve })
    }
    if (message.done) complete([{done:message.done}])
    if (message.cancel) return [{cancel:message.cancel}]
  }
}
"#;
    let mut one = bench.node("@t/async", source, 64).await;
    one.copy.turn(0, b"[]".to_vec());
    assert_eq!(one.next().await, answer("[]"));
    let input = r#"[{"call":{"id":18446744073709551615,"body":{"~id":"~42","n":9007199254740993}}}]"#;
    let Heard::Answer(call, false) = one.ask(input).await else { panic!("missing async call") };
    let call: Value = serde_json::from_slice(&call).unwrap();
    assert_eq!(call[0]["call"]["id"], u64::MAX);
    assert_eq!(call[0]["call"]["body"], json!({"~id":"~42","n":9007199254740993_u64}));
    assert_eq!(one.next().await, answer("[]"));
    let done = r#"[{"done":{"id":18446744073709551615,"body":7}}]"#;
    assert_eq!(one.ask(done).await, answer("[]"));
    assert_eq!(one.next().await, Heard::Answer(done.as_bytes().to_vec(), false));
    let cancel = r#"[{"cancel":{"id":7}}]"#;
    assert_eq!(one.ask(cancel).await, answer(cancel));
    let Heard::Answer(batch, true) = one.ask(r#"[{"new-method":{"id":77}}]"#).await else {
        panic!("missing unsupported reply");
    };
    let batch: Value = serde_json::from_slice(&batch).unwrap();
    assert_eq!(batch[0]["failed"]["id"], 77);
    assert_eq!(batch[0]["failed"]["failure"]["code"], "unsupported");
    stop(&bench, "@t/async", &one).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn large_answers_split_at_message_boundaries_and_only_the_last_piece_finishes() {
    let Some(bench) = bench() else { return };
    let mut one = bench.node("@t/pieces", r#"
export default () => [1, 2].map(id => ({done:{id, body:"x".repeat(2100000)}}))
"#, 128).await;
    one.copy.turn(1, ASK.as_bytes().to_vec());
    for id in 1..=2 {
        let Heard::Answer(bytes, last) = one.next().await else { panic!("missing part") };
        assert_eq!(last, id == 2);
        let part: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(part[0]["done"]["id"], id);
    }
    stop(&bench, "@t/pieces", &one).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_busy_copy_in_an_isolated_process_can_be_blamed_for_a_host_loss() {
    let Some(bench) = bench() else { return };
    let mut idle = bench.node("@t/idle", ECHO, 64).await;
    assert_eq!(idle.ask(ASK).await, answer(REPLY));
    let kill = "export default () => process.kill(process.pid, 'SIGKILL')";
    for alone in [false, true] {
        let mut one = bench.node("@t/crash", kill, 64).await;
        assert_eq!(one.ask(ASK).await,
            Heard::Ended(Ending::ProcessLost { running: true, alone }));
        if !alone {
            assert_eq!(idle.next().await,
                Heard::Ended(Ending::ProcessLost { running: false, alone: false }));
            idle = bench.node("@t/idle", ECHO, 64).await;
        }
        assert_eq!(idle.ask(ASK).await, answer(REPLY));
    }
    stop(&bench, "@t/idle", &idle).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_pending_push_does_not_touch_the_replacement() {
    let Some(bench) = bench() else { return };
    let mut neighbour = bench.node("@t/stay", ECHO, 64).await;
    let code = "export default (_, push) => { setInterval(() => push([{state:{body:7}}]), 200) }";
    let mut old = bench.node("@t/reload", code, 64).await;
    assert_eq!(old.ask(ASK).await, answer("[]"));
    stop(&bench, "@t/reload", &old).await;
    let mut fresh = bench.node("@t/reload", ECHO, 64).await;
    assert_eq!(fresh.ask(ASK).await, answer(REPLY));
    assert_eq!(neighbour.ask(ASK).await, answer(REPLY));
    assert!(old.heard.is_closed());
    stop(&bench, "@t/reload", &fresh).await;
    stop(&bench, "@t/stay", &neighbour).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_sandbox_removes_node_host_scripts_and_cleans_stale_ones() {
    let Some(bench) = bench() else { return };
    let runtime = bench.folder.path().join("runtime");
    fs::create_dir_all(&runtime).unwrap();
    let stale = runtime.join("node-host-99999999-0-0.mjs");
    fs::write(&stale, "// stale").unwrap();
    let mut one = bench.node("@t/cleanup", ECHO, 64).await;
    assert_eq!(one.ask(ASK).await, answer(REPLY));
    assert!(!stale.exists());
    bench.sandbox.close();
    let scripts: Vec<_> = fs::read_dir(&runtime)
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("node-host-") && name.ends_with(".mjs"))
        })
        .collect();
    assert!(scripts.is_empty(), "leftover scripts: {scripts:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_node_copy_waits_for_worker_exit_in_stopped() {
    let Some(bench) = bench() else { return };
    let mut one = bench.node("@t/node-stopped", ECHO, 64).await;
    assert_eq!(one.ask(ASK).await, answer(REPLY));
    one.copy.stop();
    tokio::time::timeout(Duration::from_secs(8), one.copy.stopped())
        .await
        .expect("Instance::stopped timed out");
    assert_eq!(bench.sandbox.left_behind(), 0);
    assert!(bench.sandbox.node_usage().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn non_empty_turn_answer_is_not_deadlocked_behind_queued_pushes() {
    let Some(bench) = bench() else { return };
    let script = r#"
export default (_, push) => {
  for (let id = 1; id <= 3; id++) push([{done:{id, body:"x".repeat(3000000)}}])
  return [{done:{id:99, body:"ok"}}]
}
"#;
    let (send, mut receipts) = mpsc::unbounded_channel();
    let mut one = bench.listen(bench.folder.path(), "@t/nonempty", script, 128, Some(send)).await;
    one.copy.turn(1, ASK.as_bytes().to_vec());
    let mut ids = Vec::new();
    let mut held = Vec::new();
    let mut answered = false;
    for _ in 0..4 {
        let Heard::Answer(bytes, last) = one.next().await else { panic!("worker stopped") };
        let receipt = receipts.try_recv().unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        if last {
            assert!(!answered);
            assert_eq!(body[0]["done"]["id"].as_u64(), Some(99));
            answered = true;
        } else {
            ids.push(body[0]["done"]["id"].as_u64().unwrap());
        }
        held.push(receipt);
        if answered {
            for consumed in held.drain(..) {
                consumed();
            }
        }
    }
    assert!(answered);
    assert_eq!(ids, [1, 2, 3]);
    stop(&bench, "@t/nonempty", &one).await;

    let mut large = bench.node("@t/large-turn", r#"
export default () => [1, 2, 3, 4].map(id => ({done:{id, body:"x".repeat(3500000)}}))
"#, 128).await;
    large.copy.turn(1, ASK.as_bytes().to_vec());
    for id in 1..=4 {
        let Heard::Answer(bytes, last) = large.next().await else { panic!("missing piece {id}") };
        assert_eq!(last, id == 4);
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body[0]["done"]["id"].as_u64(), Some(id));
    }
    stop(&bench, "@t/large-turn", &large).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn node_errors_preserve_message_and_multibyte_logs_avoid_replacement_char() {
    let Some(bench) = bench() else { return };
    let mut bad_load = bench
        .node("@t/err-load", "throw new Error('boom-load-detail')", 64)
        .await;
    let Heard::Ended(Ending::Fault { fault, detail }) = bad_load.ask(ASK).await else {
        panic!("expected load fault");
    };
    assert_eq!(fault, Fault::Load);
    assert!(detail.contains("boom-load-detail"), "{detail}");

    let mut bad_turn = bench
        .node(
            "@t/err-turn",
            "export default () => { throw new Error('boom-turn-detail') }",
            64,
        )
        .await;
    let Heard::Ended(Ending::Fault { fault, detail }) = bad_turn.ask(ASK).await else {
        panic!("expected turn fault");
    };
    assert_eq!(fault, Fault::Code);
    assert!(detail.contains("boom-turn-detail"), "{detail}");

    let mut loud = bench
        .node(
            "@t/utf8-log",
            "export default () => { console.log('中'.repeat(1000)); return [] }",
            64,
        )
        .await;
    assert_eq!(loud.ask(ASK).await, answer("[]"));
    let line = tokio::time::timeout(Duration::from_secs(5), loud.lines.recv())
        .await
        .expect("timed out waiting for log")
        .expect("missing log line");
    assert!(!line.contains('\u{FFFD}'), "{line}");
    assert!(line.contains('中'), "{line}");
    stop(&bench, "@t/utf8-log", &loud).await;

    let mut split_surrogate = bench
        .node(
            "@t/err-surrogate",
            "export default () => { const e = new Error('x'); e.stack = 'a'.repeat(2047) + '😀'; throw e }",
            64,
        )
        .await;
    let Heard::Ended(Ending::Fault { fault, detail }) = split_surrogate.ask(ASK).await else {
        panic!("expected code fault");
    };
    assert_eq!(fault, Fault::Code);
    assert_ne!(detail, "bad Node failure");
    assert!(detail.starts_with(&"a".repeat(64)), "{detail}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "1000 Worker restarts with a shared host"]
async fn repeated_stops_release_workers_and_the_last_process() {
    let Some(bench) = bench() else { return };
    let mut idle = bench.node("@t/idle", ECHO, 64).await;
    for _ in 0..1000 {
        let mut one = bench.node("@t/load", ECHO, 64).await;
        assert_eq!(one.ask(ASK).await, answer(REPLY));
        stop(&bench, "@t/load", &one).await;
        assert_eq!(bench.sandbox.left_behind(), 0);
    }
    assert_eq!(idle.ask(ASK).await, answer(REPLY));
    stop(&bench, "@t/idle", &idle).await;
    assert!(bench.sandbox.node_usage().is_empty());
}
