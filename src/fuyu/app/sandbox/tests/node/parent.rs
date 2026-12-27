use std::{
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

use super::{ASK, ECHO, REPLY, answer, bench, local};

const CHILD: &str = "FUYU_TEST_NODE_PARENT";

async fn run_child(root: &Path) {
    let mut bench = bench().expect("Node was available to the parent");
    bench.folder = tempfile::tempdir_in(root).unwrap();
    let mut one = bench.node("@t/parent", ECHO, 64).await;
    assert_eq!(one.ask(ASK).await, answer(REPLY));
    let pid = bench.sandbox.node_usage()[0].pid;
    fs::write(root.join("ready"), pid.to_string()).unwrap();
    tokio::time::sleep(Duration::from_secs(90)).await;
}

async fn read_pid(child: &mut Child, root: &Path) -> u32 {
    loop {
        if let Ok(pid) = fs::read_to_string(root.join("ready"))
            && let Ok(pid) = pid.parse::<u32>()
        {
            return pid;
        }
        assert!(child.try_wait().unwrap().is_none(), "parent exited before Node started");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn node_dies_even_if_its_parent_is_killed() {
    if let Some(root) = std::env::var_os(CHILD) {
        return run_child(Path::new(&root)).await;
    }
    let Some(node) = local::node() else { return };
    let root = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "node::parent::node_dies_even_if_its_parent_is_killed"])
        .env(CHILD, root.path())
        .stdout(Stdio::null())
        .spawn().unwrap();
    let ready = tokio::time::timeout(Duration::from_secs(70), read_pid(&mut child, root.path())).await;
    drop(child.kill());
    child.wait().unwrap();
    let pid = ready.expect("Node did not start");
    let probe = r#"
const by = Date.now() + 10000
const timer = setInterval(() => {
  try { process.kill(Number(process.argv[1]), 0) }
  catch (error) { if (error.code === "ESRCH") return clearInterval(timer); throw error }
  if (Date.now() >= by) process.exit(1)
}, 50)
"#;
    let status = Command::new(node)
        .args(["-e", probe, &pid.to_string()])
        .env_remove("NODE_OPTIONS")
        .status().unwrap();
    assert!(status.success(), "Node {pid} outlived its parent");
}
