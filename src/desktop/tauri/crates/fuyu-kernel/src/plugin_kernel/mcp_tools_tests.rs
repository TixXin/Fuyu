use std::{
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use plugin_base::{find_node, Event, HostSpec, HostState, NoContainment, NodeSearch, NodeVersion, Supervisor, Timing};
use serde_json::{json, Value};

use super::{call, list};

const BAD: &str = r#"
export const inject = ["mcp"];
export function apply(ctx) {
  let deep = { type: "string" };
  for (let level = 0; level < 10; level += 1) deep = { anyOf: [deep] };
  ctx.mcp.tool("half", {
    title: "t".repeat(79) + "\u{1F600}",
    description: "a".repeat(999) + "\u{1F600}",
    inputSchema: { type: "object", properties: { city: { description: "b".repeat(499) + "\u{1F600}", enum: ["\u2600\ufe0f"] }, deep } },
  }, () => "c".repeat(99_999) + "\u{1F600}");
  ctx.mcp.tool("fails", { description: "Fails." }, () => { throw new Error("d".repeat(1_998) + "\u{1F600}"); });
  let deeper = { type: "string" };
  for (let level = 0; level < 200; level += 1) deeper = { not: deeper };
  ctx.mcp.tool("deep", { description: "Too deep.", inputSchema: { type: "object", properties: { deeper } } }, () => "");
  ctx.mcp.tool("broken", { description: "Half a character.", inputSchema: { type: "object", properties: { city: { enum: ["\ud83d"] } } } }, () => "");
}
"#;
const GOOD: &str = r#"
export const inject = ["mcp"];
export function apply(ctx) {
  ctx.mcp.tool("hello", { description: "Says hello." }, ({ name }) => `hello ${name}`);
}
"#;

fn plugin(dir: &Path, id: &str, code: &str) {
    let folder = dir.join("packages").join(id);
    fs::create_dir_all(&folder).unwrap();
    let manifest = json!({
        "name": id, "version": "1.0.0", "type": "module", "license": "MIT", "repository": "github:ann/plugins", "engines": { "fuyu": ">=0.4.0" },
        "fuyu": {
            "manifest": 1, "displayName": { "zh-CN": id, "en": id }, "description": { "zh-CN": "测试", "en": "Test" },
            "icon": "icon.png", "categories": ["utilities"], "host": "host.mjs", "inject": { "required": ["mcp"] },
        },
    });
    fs::write(folder.join("package.json"), manifest.to_string()).unwrap();
    fs::write(folder.join("host.mjs"), code).unwrap();
}

struct Host {
    supervisor: Arc<Supervisor>,
    dir: PathBuf,
}

impl Drop for Host {
    fn drop(&mut self) {
        self.supervisor.stop();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn host() -> Host {
    let dir = std::env::temp_dir().join(format!("fuyu-mcp-tools-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    plugin(&dir, "@ann/bad", BAD);
    plugin(&dir, "@ann/good", GOOD);
    fs::write(dir.join("plugins.yml"), "- id: \"@ann/bad\"\n  source: market\n- id: \"@ann/good\"\n  source: market\n").unwrap();
    let node = match find_node(&NodeSearch::from_env(), NodeVersion(22, 0, 0)) {
        Ok(found) => found.path,
        Err(tried) => panic!("this test needs Node on this machine: {tried:?}"),
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../../packages/plugin-base/src/host/main.mjs");
    let args = vec!["--disallow-code-generation-from-strings".into(), script.into(), "--dir".into(), dir.clone().into(), "--tier".into(), "main".into()];
    let (tx, states) = mpsc::channel();
    let tx = Mutex::new(tx);
    let spec = HostSpec { program: node, args, env: Vec::new(), current_dir: None };
    let supervisor = Supervisor::start(spec, Arc::new(NoContainment), Timing::default(), move |event| {
        if let Event::State(state) = event {
            let _ = tx.lock().unwrap().send(state);
        }
    })
    .unwrap();
    let host = Host { supervisor: Arc::new(supervisor), dir };
    loop {
        match states.recv_timeout(Duration::from_secs(90)).expect("the plugin host starts") {
            HostState::Ready { .. } => return host,
            HostState::Down { reason, .. } => panic!("{reason}"),
            _ => {}
        }
    }
}

#[test]
fn a_plugin_with_broken_text_takes_no_other_plugins_tools_with_it() {
    let host = host();
    let tools = || list(Some(host.supervisor.clone()), None).unwrap();
    let names = |tools: &[Value]| -> Vec<String> { tools.iter().map(|tool| format!("{}/{}", tool["plugin"].as_str().unwrap(), tool["name"].as_str().unwrap())).collect() };
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut found = tools();
    while found.len() < 3 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        found = tools();
    }
    let mut listed = names(&found);
    listed.sort();
    assert_eq!(listed, ["@ann/bad/fails", "@ann/bad/half", "@ann/good/hello"], "only the tools that cannot be shown as they are get left out");
    let half = found.iter().find(|tool| tool["name"] == "half").unwrap();
    assert_eq!(half["inputSchema"]["properties"]["city"]["enum"], json!(["\u{2600}\u{fe0f}"]));
    assert_eq!(names(&list(Some(host.supervisor.clone()), Some("@ann/good")).unwrap()), ["@ann/good/hello"]);

    let run = |plugin: &str, tool: &str, arguments: Value| call(Some(host.supervisor.clone()), plugin, tool, arguments, None);
    assert_eq!(run("@ann/good", "hello", json!({ "name": "Ann" })), Ok("hello Ann".to_string()));
    let started = Instant::now();
    assert!(run("@ann/bad", "half", json!({})).unwrap().starts_with("ccc"));
    let failed = run("@ann/bad", "fails", json!({})).unwrap_err();
    assert!(failed.starts_with("ddd") && failed.chars().count() <= 2_000, "{}", failed.len());
    assert!(started.elapsed() < Duration::from_secs(20), "neither call waited for its time to run out: {:?}", started.elapsed());
}
