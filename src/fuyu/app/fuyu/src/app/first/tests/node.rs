use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use app_kernel::{Kernel, Limits, Options, Status, Which};
use app_market::{market::{Market, Place, Setup}, node::{Failure, State}};
use app_sandbox::Sandbox;
use app_shell_settings::Seller;
use app_system_net::{DataFolder, Net, OsProxy, PacSource, SystemSource};
use fuyu_api::{Frame, PluginRuntime, Surface, view};
use serde_json::Value;
use tokio::runtime::Handle;

use super::{Batch, Official};
use crate::{engine::connect_node, market::Stall};

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Server {
    fn open(data: &Path) -> (Self, Place, String) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let node = std::env::var_os("FUYU_NODE_PATH").unwrap_or_else(|| "node".into());
        let mut server = Self(Command::new(node)
            .arg(root.join("src/app/first/tests/market.mjs"))
            .arg(root.join("../sandbox/tests/node/counter"))
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .current_dir(data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn().expect("本机需要有 Node 才能跑插件市场用例"));
        let mut line = String::new();
        BufReader::new(server.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let info: Value = serde_json::from_str(&line).expect("本机假市场没有启动");
        let place = Place::for_trying(info["place"].to_string().as_bytes()).unwrap();
        (server, place, info["table"].to_string())
    }
}

struct Local;

impl SystemSource for Local {
    fn environment(&self, _: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy::default()
    }

    fn evaluate(&self, _: &PacSource, _: &str) -> Option<String> {
        None
    }

    fn resolve(&self, _: &str) -> std::io::Result<Vec<std::net::SocketAddr>> {
        Err(std::io::Error::other("only loopback is allowed"))
    }
}

fn now() -> i64 {
    "2026-12-26T00:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond()
}

async fn page(kernel: &Kernel, id: &str, label: &str) {
    tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            match kernel.status(id) {
                Some(Status::Running) => break,
                Some(Status::Broken { why }) => panic!("{id}: {why}"),
                _ => tokio::time::sleep(Duration::from_millis(25)).await,
            }
        }
    }).await.unwrap();
    let bytes = kernel.render(id, Surface::page("main"), Frame::default()).await.unwrap();
    let tree: view::Node = serde_json::from_slice(&bytes).unwrap();
    view::check(&tree).unwrap();
    let view::Node::Button(button) = tree else { panic!("{id} 没有画出按钮") };
    assert_eq!(button.label, label);
}

#[tokio::test(flavor = "multi_thread")]
async fn first_open_and_settings_share_one_verified_node_and_each_render_a_page() {
    let data = tempfile::tempdir().unwrap();
    let (_server, place, table) = Server::open(data.path());
    let downloads = data.path().join("downloads");
    let sandbox = Arc::new(Sandbox::new(app_sandbox::Options {
        program: "no-wasm-host".into(),
        args: Vec::new(),
        reopen: None,
        note: Arc::new(|line| eprintln!("{line}")),
    }));
    let kernel = Arc::new(Kernel::new(Options {
        home: data.path().join("plugins"),
        runner: sandbox.clone(),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Limits { unopened: Duration::from_secs(600), start: Duration::from_secs(60), ..Limits::default() },
        runtime: Handle::current(),
    }));
    let sources = Arc::new(DataFolder(Arc::new(|_: &str| PathBuf::new())));
    let market = Market::for_trying(Setup {
        kernel: Arc::clone(&kernel),
        net: Net::with_system("fuyu-test", sources, Arc::new(|_| {}), Arc::new(Local)),
        data: data.path(),
        place,
        version: "1.0.0",
        now,
        locale: Box::new(|| "en".into()),
        tell: Box::new(|| {}),
    }, &table).unwrap();
    connect_node(&market, &sandbox).await;
    kernel.start(Which::All).await;
    market.refresh().await.unwrap();
    let stall = Stall { market: Arc::clone(&market), runtime: Handle::current() };
    let shop = stall.shop();
    assert_eq!(shop.goods.len(), 2);
    assert!(shop.goods.iter().all(|good| good.runtime == PluginRuntime::Node));
    assert!(!downloads.exists() && sandbox.node_usage().is_empty());
    let first = Official { market: Arc::clone(&market) };
    let one = "@fuyu/sample-one";
    let two = "@fuyu/sample-two";
    let blocked = data.path().join("runtime");
    std::fs::write(&blocked, b"occupied").unwrap();
    assert!(stall.put(one, false).await.unwrap_err().contains("Node"));
    let shop = stall.shop();
    let failed = shop.goods.iter().find(|good| good.id == one).unwrap();
    assert!(failed.hitch.is_some() && failed.going.is_none() && failed.installed.is_none());
    assert!(kernel.plugins().is_empty() && !downloads.exists());
    std::fs::remove_file(&blocked).unwrap();
    let (from_market, from_list) = tokio::join!(
        stall.put(one, false),
        first.install(vec![two.into()], Arc::new(AtomicBool::new(false)), |id| assert_eq!(id, two)),
    );
    from_market.unwrap();
    from_list.unwrap();
    let shop = stall.shop();
    assert_eq!(shop.goods.len(), 2);
    assert!(shop.goods.iter().all(|good| good.hitch.is_none() && good.installed.is_some()), "{shop:?}");
    assert_eq!(std::fs::read_to_string(&downloads).unwrap(), "node\n");
    assert!(matches!(market.node_status(), State::Ready(_)));
    page(&kernel, one, "sample-one 0").await;
    page(&kernel, two, "sample-two 0").await;
    assert_eq!(sandbox.node_usage().len(), 1);
    kernel.uninstall(one, false).await.unwrap();
    assert_eq!(market.remove_node().await, Err(Failure::Busy));
    kernel.uninstall(two, false).await.unwrap();
    assert!(sandbox.node_usage().is_empty());
    let cache = market.node_cache().await.unwrap();
    assert!(cache.removable && cache.bytes > 0 && cache.installed == 0);
    market.remove_node().await.unwrap();
    assert_eq!(market.node_status(), State::Missing);
    assert_eq!(market.node_cache().await.unwrap().bytes, 0);
    kernel.close().await;
    sandbox.close();
}
