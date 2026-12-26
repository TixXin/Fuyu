#[path = "../../kernel/tests/fake/mod.rs"]
mod fake;

use std::{
    collections::HashMap,
    io::{Cursor, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{Patience, Source, Status, Why};
use app_market::market::{Agreed, FOLDER, Hosts, Key, Market, Moved, Place, Setup, State, Stuck, Trust};
use app_system_net::{Changed, DataFolder, Net, OsProxy, PacSource, SystemSource};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use base64::{Engine, engine::general_purpose::STANDARD};
use fake::{World, lock, plain, quiet};
use fuyu_api::{Inbound, PluginRuntime};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const HOUR: i64 = 60 * 60 * 1000;
const NOON: i64 = 1_798_200_000_000;

fn noon() -> i64 {
    NOON
}

fn eight_days_later() -> i64 {
    NOON + 8 * 24 * HOUR
}

fn six_days_later() -> i64 {
    NOON + 6 * 24 * HOUR
}

fn time(at: i64) -> String {
    jiff::Timestamp::from_millisecond(at).unwrap().to_string()
}

fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

struct Pen(Ed25519KeyPair);

impl Pen {
    fn new(seed: u8) -> Self {
        Self(Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap())
    }

    fn key(&self) -> Key {
        Key::of(self.0.public_key().as_ref())
    }

    fn sign(&self, text: &str) -> Value {
        json!({ "keyId": self.key().key_id, "signature": STANDARD.encode(self.0.sign(text.as_bytes())) })
    }
}

struct Untouched;

impl SystemSource for Untouched {
    fn environment(&self, _: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy::default()
    }

    fn evaluate(&self, _: &PacSource, _: &str) -> Option<String> {
        None
    }

    fn watch(&self, _: Changed) -> app_system_base::Result<Option<app_system_base::subscription::Subscription>> {
        Ok(None)
    }
}

#[derive(Default)]
struct Shelves {
    files: HashMap<String, Vec<u8>>,
    pause: Option<(tokio::sync::oneshot::Sender<()>, std::sync::mpsc::Receiver<()>)>,
    cut_after: Option<usize>,
    no_ranges: bool,
    asked: Vec<(String, u64)>,
}

struct Shop {
    address: String,
    shelves: Arc<Mutex<Shelves>>,
    index: Pen,
    revocation: Pen,
}

fn answer(mut socket: TcpStream, shelves: &Mutex<Shelves>) -> Option<()> {
    socket.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut asked = Vec::new();
    let mut byte = [0];
    while !asked.ends_with(b"\r\n\r\n") {
        socket.read_exact(&mut byte).ok()?;
        asked.push(byte[0]);
    }
    let asked = String::from_utf8(asked).ok()?.to_lowercase();
    let path = asked.split(' ').nth(1)?.trim_start_matches('/').to_owned();
    let range = asked.lines().find_map(|line| line.strip_prefix("range: bytes=")?.strip_suffix('-')?.parse::<usize>().ok());
    let (whole, cut, pause) = {
        let mut shelves = lock(shelves);
        shelves.asked.push((path.clone(), range.unwrap_or_default() as u64));
        let range = range.filter(|_| !shelves.no_ranges);
        let whole = shelves.files.get(&path).cloned().map(|file| (file, range));
        if path.ends_with(".fuyu") {
            (whole, shelves.cut_after.take(), shelves.pause.take())
        } else {
            (whole, None, None)
        }
    };
    if let Some((arrived, resume)) = pause {
        arrived.send(()).ok()?;
        resume.recv_timeout(Duration::from_secs(30)).ok()?;
    }
    let (status, headers, body) = match whole {
        None => ("404 Not Found", String::new(), Vec::new()),
        Some((file, Some(from))) if from >= file.len() => ("416 Range Not Satisfiable", String::new(), Vec::new()),
        Some((file, Some(from))) => {
            let headers = format!("Content-Range: bytes {from}-{}/{}\r\n", file.len() - 1, file.len());
            ("206 Partial Content", headers, file[from..].to_vec())
        }
        Some((file, None)) => ("200 OK", String::new(), file),
    };
    let head = format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    socket.write_all(head.as_bytes()).ok()?;
    socket.write_all(&body[..cut.unwrap_or(body.len()).min(body.len())]).ok()
}

fn packed(folder: &Path, more: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for file in std::fs::read_dir(folder).unwrap().flatten() {
        zip.start_file(file.file_name().to_str().unwrap(), options).unwrap();
        zip.write_all(&std::fs::read(file.path()).unwrap()).unwrap();
    }
    for (name, content) in more {
        zip.start_file(*name, options).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

impl Shop {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let shelves: Arc<Mutex<Shelves>> = Arc::default();
        let seen = Arc::clone(&shelves);
        std::thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                let seen = Arc::clone(&seen);
                std::thread::spawn(move || answer(socket, &seen));
            }
        });
        let shop = Self { address, shelves, index: Pen::new(1), revocation: Pen::new(2) };
        shop.revoke(1, &json!([]));
        shop
    }

    fn put(&self, name: &str, content: impl Into<Vec<u8>>) {
        lock(&self.shelves).files.insert(name.to_owned(), content.into());
    }

    fn take(&self, name: &str) -> Option<Vec<u8>> {
        lock(&self.shelves).files.remove(name)
    }

    fn sealed(&self, name: &str, pen: &Pen, document: &Value) {
        let text = document.to_string();
        self.put(&format!("{name}.sig"), pen.sign(&text).to_string());
        self.put(name, text);
    }

    fn revoke(&self, serial: u64, entries: &Value) {
        self.revoke_and(serial, entries, "0.1.0");
    }

    fn revoke_and(&self, serial: u64, entries: &Value, others_need: &str) {
        let document = json!({ "format": 4, "serial": serial, "generatedAt": time(NOON - HOUR), "expires": time(NOON + 30 * 24 * HOUR), "entries": entries, "withdrawn": [], "othersNeed": others_need });
        self.sealed("revoked.v4.json", &self.revocation, &document);
    }

    fn move_to(&self, mirror: &str) {
        for name in ["index.v4.json", "index.v4.json.sig", "revoked.v4.json", "revoked.v4.json.sig"] {
            if let Some(file) = self.take(name) {
                self.put(&format!("{mirror}/{}/{name}", self.address), file);
            }
        }
    }

    fn list(&self, serial: u64, plugins: &[Value]) {
        self.sealed("index.v4.json", &self.index, &self.document(serial, plugins));
    }

    fn document(&self, serial: u64, plugins: &[Value]) -> Value {
        json!({ "format": 4, "serial": serial, "generatedAt": time(NOON - HOUR), "expires": time(NOON + 30 * 24 * HOUR), "revokedSerial": 1, "plugins": plugins })
    }

    fn release(&self, id: &str, version: &str, bytes: &[u8]) -> Value {
        let file = format!("{}-{version}.fuyu", id.trim_start_matches("@fuyu/").replace(['@', '/'], ""));
        self.put(&file, bytes);
        let owner = if id.starts_with("@fuyu/") { "TixXin/fuyu".to_owned() } else { format!("{}/plugins", id[1..].split('/').next().unwrap()) };
        json!({
            "version": version, "repository": format!("https://github.com/{owner}"), "commit": "0".repeat(40),
            "url": format!("{}/{file}", self.address), "sha256": sum(bytes), "size": bytes.len(),
            "publishedAt": time(NOON - 10 * 24 * HOUR), "icon": "puzzle",
            "title": { "zh": "甲", "en": "A" }, "summary": { "zh": "甲", "en": "A" },
        })
    }

    fn asked(&self, name: &str) -> Vec<u64> {
        let shelves = lock(&self.shelves);
        shelves.asked.iter().filter(|(path, _)| path == name).map(|(_, from)| *from).collect()
    }
}

fn official(id: &str, versions: &[Value]) -> Value {
    json!({ "id": id, "publisher": { "github": "TixXin", "official": true }, "versions": versions })
}

fn by(pen: &Pen, id: &str, mut versions: Vec<Value>) -> Value {
    for version in &mut versions {
        let text = ["version", "repository", "commit"].map(|key| version[key].as_str().unwrap().to_owned());
        let text = text.join("\n");
        let signed = match version.get("runtime").and_then(Value::as_str) {
            Some(runtime) => format!("fuyu-plugin-commit/2\n{id}\n{text}\n{runtime}"),
            None => format!("fuyu-plugin-commit/1\n{id}\n{text}"),
        };
        version["authorSignature"] = pen.sign(&signed);
    }
    let owner = id[1..].split('/').next().unwrap();
    json!({ "id": id, "publisher": { "github": owner, "official": false }, "authorKeys": [pen.key()], "versions": versions })
}

struct Bench {
    world: World,
    shop: Shop,
    told: Arc<AtomicUsize>,
    net: Net,
}

impl Bench {
    fn new() -> Self {
        let world = World::new();
        world.fakes.script("quiet", quiet);
        world.fakes.script("broken", || plain(&[], |_, _| fake::crash()));
        let sources = Arc::new(DataFolder(Arc::new(|_: &str| PathBuf::new())));
        let net = Net::with_system("fuyu-test", sources, Arc::new(|_| {}), Arc::new(Untouched));
        Self { world, shop: Shop::new(), told: Arc::default(), net }
    }

    fn market_at(&self, now: fn() -> i64) -> Arc<Market> {
        self.market_with(now, &[])
    }

    fn market_with(&self, now: fn() -> i64, mirrors: &[&str]) -> Arc<Market> {
        let told = Arc::clone(&self.told);
        Market::open(Setup {
            kernel: Arc::clone(&self.world.kernel),
            net: self.net.clone(),
            data: self.world.home.path(),
            place: Place {
                folder: self.shop.address.clone(),
                mirrors: mirrors.iter().map(|name| format!("{}/{name}/", self.shop.address)).collect(),
                trust: Trust { index: vec![self.shop.index.key()], revocation: vec![self.shop.revocation.key()] },
                hosts: Hosts::AlsoThisMachine,
            },
            version: "1.0.0",
            now,
            locale: Box::new(|| "zh-CN".into()),
            tell: Box::new(move || {
                told.fetch_add(1, Ordering::SeqCst);
            }),
        })
        .unwrap()
    }

    fn market(&self) -> Arc<Market> {
        self.market_at(noon)
    }

    fn package(&self, id: &str, version: &str, script: &str) -> Vec<u8> {
        packed(&self.world.package(id, version, script, ""), &[("assets/big.bin", (0..200_000_u32).flat_map(|n| (n.wrapping_mul(2_654_435_761)).to_le_bytes()).collect())])
    }

    fn release(&self, id: &str, version: &str) -> Value {
        self.shop.release(id, version, &self.package(id, version, "quiet"))
    }

    fn version(&self, id: &str) -> Option<String> {
        self.world.kernel.plugins().into_iter().find(|plugin| &*plugin.id == id).map(|plugin| plugin.version)
    }

    fn market_folder(&self) -> PathBuf {
        self.world.home.path().join(FOLDER)
    }
}

async fn pressed(market: &Market, id: &str) -> Result<String, Stuck> {
    market.put(id, Patience::User, Agreed::Pressed).await
}

const B: &str = "@fuyu/b";

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_is_found_installed_updated_and_taken_away() {
    let bench = Bench::new();
    let market = bench.market();
    assert_eq!(market.shelf().state, State::Never);
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    market.refresh().await.unwrap();
    let shelf = market.shelf();
    assert_eq!((shelf.state, shelf.items.len(), shelf.checked), (State::Ready, 1, Some(NOON)));
    assert_eq!((shelf.items[0].version.as_str(), shelf.items[0].installed.clone()), ("1.0.0", None));
    assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()));
    bench.world.up(B).await;
    let plugin = &bench.world.kernel.plugins()[0];
    assert_eq!((&plugin.source, plugin.official), (&Source::Official, true));
    assert_eq!(pressed(&market, B).await, Err(Stuck::NothingNewer));

    bench.shop.list(2, &[official(B, &[bench.release(B, "1.0.0"), bench.release(B, "1.1.0")])]);
    market.refresh().await.unwrap();
    let item = market.shelf().items.remove(0);
    assert!(item.can_update && item.installed.as_deref() == Some("1.0.0") && item.version == "1.1.0");
    market.keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.1.0"));
    bench.world.up(B).await;
    assert!(!market.shelf().items[0].can_update);
    let left = std::fs::read_dir(bench.market_folder().join("downloads")).unwrap().count();
    assert_eq!(left, 0);

    bench.world.kernel.uninstall(B, false).await.unwrap();
    let item = market.shelf().items.remove(0);
    assert_eq!((item.installed, item.can_update, item.version.as_str()), (None, false, "1.1.0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_is_not_signed_was_changed_or_is_older_is_not_used() {
    let bench = Bench::new();
    let market = bench.market();
    let one = [official(B, &[bench.release(B, "1.0.0")])];
    bench.shop.list(5, &one);
    market.refresh().await.unwrap();
    let good = market.shelf();
    let not_used = async |what: &str| {
        let why = market.refresh().await.unwrap_err();
        assert!(matches!(why, Stuck::NotTrusted(_) | Stuck::Behind(_)), "{what}: {why:?}");
        assert_eq!(market.shelf().items, good.items, "{what}");
        assert_eq!(market.shelf().trouble, Some(why), "{what}");
    };
    let mut changed = bench.shop.document(6, &one);
    changed["plugins"][0]["versions"][0]["runtime"] = "rust".into();
    bench.shop.sealed("index.v4.json", &bench.shop.index, &changed);
    changed["plugins"][0]["versions"][0]["runtime"] = "node".into();
    bench.shop.put("index.v4.json", changed.to_string());
    not_used("a changed runtime").await;
    bench.shop.list(4, &[]);
    not_used("an older list").await;
    let newer = bench.shop.document(6, &[]);
    bench.shop.sealed("index.v4.json", &bench.shop.revocation, &newer);
    not_used("the key for revocations").await;
    bench.shop.sealed("index.v4.json", &Pen::new(3), &newer);
    not_used("the key of a stranger").await;
    bench.shop.list(6, &[]);
    bench.shop.put("index.v4.json", newer.to_string().replace("\"serial\":6", "\"serial\":7"));
    not_used("a changed text").await;
    bench.shop.put("index.v4.json.sig", "[]");
    not_used("no signature").await;

    let again = bench.market();
    assert_eq!(again.shelf().items, good.items);
    bench.shop.list(4, &[]);
    assert!(matches!(again.refresh().await, Err(Stuck::Behind(_))));
    let text = bench.market_folder().join("index.v4.json");
    std::fs::write(&text, bench.shop.document(9, &[]).to_string()).unwrap();
    assert_eq!(bench.market().shelf().state, State::Never);
    bench.shop.list(4, &[]);
    let forgot = bench.market();
    assert!(matches!(forgot.refresh().await, Err(Stuck::Behind(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_list_is_used_offline_for_a_week() {
    let bench = Bench::new();
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    bench.market().refresh().await.unwrap();
    for name in ["index.v4.json", "index.v4.json.sig", "revoked.v4.json", "revoked.v4.json.sig"] {
        bench.shop.take(name);
    }
    let market = bench.market_at(six_days_later);
    assert!(matches!(market.refresh().await, Err(Stuck::Offline(_))));
    assert_eq!((market.shelf().state, market.shelf().items.len()), (State::Ready, 1));
    assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()));
    let market = bench.market_at(eight_days_later);
    assert_eq!((market.shelf().state, market.shelf().items.len()), (State::TooOld, 0));
    assert!(matches!(pressed(&market, B).await, Err(Stuck::Offline(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_was_cut_goes_on_where_it_stopped() {
    let bench = Bench::new();
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    lock(&bench.shop.shelves).cut_after = Some(300_000);
    assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()));
    let asked = bench.shop.asked("b-1.0.0.fuyu");
    assert_eq!(asked.len(), 2);
    assert!(asked[0] == 0 && asked[1] > 0 && asked[1] <= 300_000, "{asked:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_part_from_before_is_used_and_a_spoiled_one_is_thrown_away() {
    let bench = Bench::new();
    let release = bench.release(B, "1.0.0");
    bench.shop.list(1, &[official(B, std::slice::from_ref(&release))]);
    let market = bench.market();
    market.refresh().await.unwrap();
    let part = bench.market_folder().join("downloads").join(format!("{}.part", release["sha256"].as_str().unwrap()));
    std::fs::create_dir_all(part.parent().unwrap()).unwrap();
    let whole = lock(&bench.shop.shelves).files["b-1.0.0.fuyu"].clone();
    for (left, no_ranges, asked) in [
        (whole[..1000].to_vec(), false, vec![1000]),
        (whole[..1000].to_vec(), true, vec![1000]),
        (vec![7; 1000], false, vec![1000, 0]),
        (vec![7; whole.len()], false, vec![0]),
        (vec![7; whole.len() + 5], false, vec![0]),
        (whole.clone(), false, vec![]),
    ] {
        std::fs::write(&part, left).unwrap();
        {
            let mut shelves = lock(&bench.shop.shelves);
            shelves.asked.clear();
            shelves.no_ranges = no_ranges;
        }
        assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()), "{asked:?}");
        assert_eq!(bench.shop.asked("b-1.0.0.fuyu"), asked);
        bench.world.kernel.uninstall(B, false).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_author_and_the_package_must_agree_with_the_listed_runtime() {
    let bench = Bench::new();
    let market = bench.market();
    let id = "@ann/b";
    let pen = Pen::new(5);
    let mut wrong = bench.release(id, "1.0.0");
    wrong["runtime"] = "node".into();
    let mut listing = by(&pen, id, vec![wrong]);
    listing["versions"][0]["runtime"] = "rust".into();
    bench.shop.list(1, std::slice::from_ref(&listing));
    market.refresh().await.unwrap();
    assert!(market.shelf().items.is_empty());

    listing["versions"][0]["runtime"] = "node".into();
    bench.shop.list(2, &[listing]);
    market.refresh().await.unwrap();
    assert_eq!(market.shelf().items[0].runtime, PluginRuntime::Node);
    assert!(matches!(pressed(&market, id).await, Err(Stuck::Damaged(why)) if why.contains("runtime")));
    assert_eq!(bench.version(id), None);

    let folder = bench.world.package(id, "2.0.0", "quiet", r#"runtime = "node""#);
    std::fs::remove_file(folder.join("plugin.wasm")).unwrap();
    let bytes = packed(&folder, &[("dist/host.js", b"export default {}".to_vec())]);
    let mut release = bench.shop.release(id, "2.0.0", &bytes);
    release["runtime"] = "node".into();
    bench.shop.list(3, &[by(&pen, id, vec![release])]);
    market.refresh().await.unwrap();
    assert_eq!(pressed(&market, id).await, Ok("2.0.0".into()));
    assert_eq!(bench.world.kernel.plugins()[0].runtime, PluginRuntime::Node);
    assert_eq!(bench.world.fakes.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_package_that_is_not_the_listed_one_is_never_installed() {
    let bench = Bench::new();
    let release = bench.release(B, "1.0.0");
    let good = bench.shop.take("b-1.0.0.fuyu").unwrap();
    let mut changed = good.clone();
    changed[1000] ^= 1;
    let longer = [&good[..], b"more"].concat();
    let shorter = good[..good.len() - 1].to_vec();
    bench.shop.list(1, &[official(B, &[release])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    for (what, bytes) in [("changed", changed), ("longer", longer), ("shorter", shorter)] {
        bench.shop.put("b-1.0.0.fuyu", bytes);
        let why = pressed(&market, B).await.unwrap_err();
        assert!(matches!(why, Stuck::NotTrusted(_) | Stuck::Offline(_)), "{what}: {why:?}");
        assert_eq!(bench.version(B), None, "{what}");
        assert_eq!(market.shelf().items[0].stuck, Some(why));
    }
    let another = bench.shop.release(B, "1.0.0", &bench.package("@fuyu/c", "1.0.0", "quiet"));
    bench.shop.list(2, &[official(B, &[another])]);
    market.refresh().await.unwrap();
    assert!(matches!(pressed(&market, B).await, Err(Stuck::Damaged(_))));
    let mut other_version = bench.release(B, "1.0.1");
    other_version["version"] = "9.0.0".into();
    bench.shop.list(3, &[official(B, &[other_version])]);
    market.refresh().await.unwrap();
    assert!(matches!(pressed(&market, B).await, Err(Stuck::Damaged(_))));
    let program = packed(&bench.world.package(B, "9.1.0", "quiet", ""), &[("run.exe", b"MZ".to_vec())]);
    bench.shop.list(4, &[official(B, &[bench.shop.release(B, "9.1.0", &program)])]);
    market.refresh().await.unwrap();
    assert!(matches!(pressed(&market, B).await, Err(Stuck::Damaged(_))));
    assert_eq!(bench.world.kernel.plugins().len(), 0);
    bench.shop.put("b-1.0.0.fuyu", good);
}

#[tokio::test(flavor = "multi_thread")]
async fn updating_by_itself_can_be_turned_off_and_keeps_that_choice() {
    let bench = Bench::new();
    bench.world.install(B, "quiet", "").await;
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.1.0")])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    assert!(market.shelf().by_itself);
    market.choose(|chosen| chosen.by_itself = false).unwrap();
    market.keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.0.0"));
    let again = bench.market();
    assert!(!again.shelf().by_itself);
    again.keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.0.0"));
    assert_eq!(pressed(&again, B).await, Ok("1.1.0".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_cannot_reinstall_or_replace_a_new_installation() {
    for reinstall in [false, true] {
        let bench = Bench::new();
        bench.world.install(B, "quiet", "").await;
        bench.world.up(B).await;
        bench.shop.list(1, &[official(B, &[bench.release(B, "1.1.0")])]);
        let market = bench.market();
        market.refresh().await.unwrap();
        let (arrived, waiting) = tokio::sync::oneshot::channel();
        let (resume, paused) = std::sync::mpsc::channel();
        lock(&bench.shop.shelves).pause = Some((arrived, paused));
        let updating = tokio::spawn(async move {
            market.put(B, Patience::Background, Agreed::OnlyByItself).await
        });
        tokio::time::timeout(Duration::from_secs(30), waiting).await.unwrap().unwrap();
        bench.world.kernel.uninstall(B, false).await.unwrap();
        if reinstall {
            bench.world.install(B, "quiet", "").await;
            bench.world.up(B).await;
        }
        resume.send(()).unwrap();
        assert_eq!(updating.await.unwrap(), Err(Stuck::NothingNewer));
        assert_eq!(bench.version(B).as_deref(), reinstall.then_some("1.0.0"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_temporary_disk_failure_allows_the_same_release_on_the_next_check() {
    let bench = Bench::new();
    bench.world.install(B, "quiet", "").await;
    bench.world.up(B).await;
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.1.0")])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    let blocked = bench.world.inside("snapshots");
    std::fs::write(&blocked, "full").unwrap();
    market.keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.0.0"));
    assert!(matches!(&market.shelf().items[0].stuck, Some(Stuck::Disk(_))));
    std::fs::remove_file(blocked).unwrap();
    bench.world.up(B).await;
    bench.market().keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.1.0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_that_does_not_start_is_put_back_and_not_tried_again_by_itself() {
    let bench = Bench::new();
    bench.world.install(B, "quiet", "").await;
    bench.world.up(B).await;
    let broken = bench.shop.release(B, "1.1.0", &bench.package(B, "1.1.0", "broken"));
    bench.shop.list(1, &[official(B, std::slice::from_ref(&broken))]);
    let market = bench.market();
    market.refresh().await.unwrap();
    market.keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.0.0"));
    bench.world.up(B).await;
    market.keep_up().await;
    assert_eq!(bench.shop.asked("b-1.1.0.fuyu").len(), 1);
    bench.shop.list(2, &[official(B, &[broken, bench.release(B, "1.1.1")])]);
    market.refresh().await.unwrap();
    market.keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.1.1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_never_starts_the_plugin_from_nothing() {
    let bench = Bench::new();
    bench.world.fakes.script("counts", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                let now = out.state.as_u64().unwrap_or_default() + 1;
                out.keep(json!(now));
            }
            Ok(())
        })
    });
    bench.world.install(B, "counts", "").await;
    bench.world.up(B).await;
    bench.shop.list(1, &[official(B, &[bench.shop.release(B, "1.1.0", &bench.package(B, "1.1.0", "counts"))])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    let before = lock(&bench.world.news).len();
    market.keep_up().await;
    assert_eq!(bench.version(B).as_deref(), Some("1.1.0"));
    assert_eq!(bench.world.heard(B, "\"state\":1"), 1);
    let news = lock(&bench.world.news);
    let off = news[before..].iter().any(|news| matches!(news, app_kernel::News::Status { status: Status::Off { .. }, .. }));
    assert!(!off, "{:?}", &news[before..]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_plugin_stops_and_comes_back_with_a_good_version() {
    let bench = Bench::new();
    bench.world.install(B, "quiet", "").await;
    bench.world.up(B).await;
    let entry = json!([{ "id": "one", "name": B, "version": "1.0.0", "level": "disable", "reason": { "zh": "会丢数据", "en": "loses data" } }]);
    bench.shop.revoke(2, &entry);
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    let revoked = Some(Status::Off { why: Some(Why::Revoked { detail: "会丢数据".into() }) });
    assert_eq!(bench.world.kernel.status(B), revoked);
    bench.shop.revoke(1, &json!([]));
    assert!(matches!(market.refresh().await, Err(Stuck::Behind(_))));
    assert_eq!(bench.world.kernel.status(B), revoked);
    bench.shop.revoke(3, &json!([]));
    bench.shop.list(2, &[official(B, &[bench.release(B, "1.0.0"), bench.release(B, "1.0.1")])]);
    market.refresh().await.unwrap();
    assert_eq!(bench.world.kernel.status(B), revoked);
    market.keep_up().await;
    bench.world.up(B).await;
    assert_eq!(bench.version(B).as_deref(), Some("1.0.1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_newest_revocations_nothing_is_installed() {
    let bench = Bench::new();
    let mut document = bench.shop.document(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    document["revokedSerial"] = 2.into();
    bench.shop.sealed("index.v4.json", &bench.shop.index, &document);
    let market = bench.market();
    assert_eq!(market.refresh().await, Err(Stuck::Expired));
    assert_eq!(pressed(&market, B).await, Err(Stuck::Expired));
    bench.shop.revoke(2, &json!([]));
    assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_with_old_revocations_is_passed_over_for_one_with_the_newest() {
    let bench = Bench::new();
    bench.world.install(B, "quiet", "").await;
    let entry = json!([{ "id": "one", "name": B, "version": "1.0.0", "level": "disable", "reason": { "zh": "坏", "en": "bad" } }]);
    bench.shop.revoke(2, &entry);
    bench.shop.move_to("good");
    bench.shop.revoke(1, &json!([]));
    let mut document = bench.shop.document(1, &[official(B, &[bench.release(B, "1.0.1")])]);
    document["revokedSerial"] = 2.into();
    bench.shop.sealed("index.v4.json", &bench.shop.index, &document);
    let market = bench.market_with(noon, &["good"]);
    market.refresh().await.unwrap();
    assert!(matches!(bench.world.kernel.status(B), Some(Status::Off { why: Some(Why::Revoked { .. }) })));
    assert_eq!(pressed(&market, B).await, Ok("1.0.1".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mirror_that_stays_behind_does_not_hide_what_is_new() {
    let bench = Bench::new();
    bench.shop.list(1, &[]);
    bench.shop.move_to("slow");
    bench.shop.revoke(1, &json!([]));
    bench.shop.list(1, &[]);
    bench.shop.move_to("good");
    let market = bench.market_with(noon, &["slow", "good"]);
    market.refresh().await.unwrap();
    assert_eq!(market.shelf().items.len(), 0);
    bench.shop.revoke(1, &json!([]));
    bench.shop.list(2, &[official(B, &[bench.release(B, "1.0.0")])]);
    bench.shop.move_to("good");
    market.refresh().await.unwrap();
    assert_eq!(market.shelf().items.len(), 1);
    bench.shop.revoke(1, &json!([]));
    bench.shop.list(3, &[]);
    let before = bench.shop.asked(&format!("good/{}/index.v4.json.sig", bench.shop.address)).len();
    market.refresh().await.unwrap();
    assert_eq!(market.shelf().items.len(), 0);
    let after = bench.shop.asked(&format!("good/{}/index.v4.json.sig", bench.shop.address)).len();
    assert_eq!(before, after, "a mirror is only asked when the usual place does not answer");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_plugin_stays_off_when_the_list_is_lost_until_it_is_read_again() {
    let bench = Bench::new();
    bench.world.install(B, "quiet", "").await;
    let entry = json!([{ "id": "one", "name": B, "version": "1.0.0", "level": "disable", "reason": { "zh": "坏", "en": "bad" } }]);
    bench.shop.revoke(2, &entry);
    bench.shop.list(1, &[]);
    bench.market().refresh().await.unwrap();
    let is_off = || matches!(bench.world.kernel.status(B), Some(Status::Off { why: Some(Why::Revoked { .. }) }));
    assert!(is_off());
    for file in std::fs::read_dir(bench.market_folder()).unwrap().flatten() {
        if file.file_name().to_string_lossy().starts_with("state") {
            std::fs::remove_file(file.path()).unwrap();
        }
    }
    let market = bench.market();
    market.apply_revoked().await;
    let why = bench.world.kernel.turn_on(B).await.unwrap_err();
    assert!(why.contains("withdrawn"), "nothing is known yet: {why}");
    bench.shop.revoke(3, &json!([]));
    market.refresh().await.unwrap();
    bench.world.up(B).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_official_file_needs_a_list_of_revocations_that_is_not_too_old() {
    let bench = Bench::new();
    let entry = json!([{ "id": "one", "name": B, "version": "1.0.0", "level": "disable", "reason": { "zh": "坏", "en": "bad" } }]);
    bench.shop.revoke(1, &entry);
    bench.shop.list(1, &[]);
    let market = bench.market();
    assert_eq!(market.allows(B, "1.0.1"), Err(Stuck::Expired));
    market.refresh().await.unwrap();
    assert_eq!(market.allows(B, "1.0.1"), Ok(()));
    assert_eq!(market.allows(B, "1.0.0"), Err(Stuck::Withdrawn("坏".into())));
    assert_eq!(bench.market_at(|| NOON + 91 * 24 * HOUR).allows(B, "1.0.1"), Err(Stuck::Expired));
    let mut document = bench.shop.document(2, &[]);
    document["revokedSerial"] = 9.into();
    bench.shop.sealed("index.v4.json", &bench.shop.index, &document);
    assert_eq!(market.refresh().await, Err(Stuck::Expired));
    assert_eq!(market.allows(B, "1.0.1"), Err(Stuck::Expired));
}

#[tokio::test(flavor = "multi_thread")]
async fn somebody_elses_plugin_waits_for_a_yes_when_its_signer_or_home_changes() {
    let bench = Bench::new();
    let id = "@ann/b";
    let (ann, other) = (Pen::new(5), Pen::new(6));
    bench.shop.list(1, &[by(&ann, id, vec![bench.release(id, "1.0.0")])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    assert_eq!(pressed(&market, id).await, Ok("1.0.0".into()));
    assert_eq!(bench.world.kernel.plugins()[0].source, Source::Market);
    bench.shop.list(2, &[by(&ann, id, vec![bench.release(id, "1.1.0")])]);
    market.refresh().await.unwrap();
    market.keep_up().await;
    assert_eq!(bench.version(id).as_deref(), Some("1.1.0"));

    bench.shop.list(3, &[by(&other, id, vec![bench.release(id, "1.2.0")])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    market.keep_up().await;
    assert_eq!(bench.version(id).as_deref(), Some("1.1.0"));
    assert_eq!(market.shelf().items[0].moved, Some(Moved::Signer));
    assert_eq!(pressed(&market, id).await, Err(Stuck::Moved(Moved::Signer)));
    assert_eq!(market.put(id, Patience::User, Agreed::AlsoMoved).await, Ok("1.2.0".into()));

    let mut moved = bench.release(id, "1.3.0");
    moved["repository"] = "https://github.com/ann/elsewhere".into();
    bench.shop.list(4, &[by(&other, id, vec![moved])]);
    market.refresh().await.unwrap();
    market.keep_up().await;
    assert_eq!(bench.version(id).as_deref(), Some("1.2.0"));
    assert_eq!(market.shelf().items[0].moved, Some(Moved::Repository));
}

#[tokio::test(flavor = "multi_thread")]
async fn plugins_from_others_wait_until_fuyu_itself_is_new_enough() {
    let bench = Bench::new();
    let id = "@ann/b";
    bench.world.install(id, "quiet", "").await;
    bench.world.install(B, "quiet", "").await;
    bench.shop.list(1, &[by(&Pen::new(5), id, vec![bench.release(id, "1.1.0")])]);
    bench.shop.revoke_and(2, &json!([]), "1.0.1");
    let market = bench.market();
    market.refresh().await.unwrap();
    assert!(matches!(bench.world.kernel.status(id), Some(Status::Off { why: Some(Why::Revoked { .. }) })));
    assert!(!matches!(bench.world.kernel.status(B), Some(Status::Off { .. })));
    assert_eq!(pressed(&market, id).await, Err(Stuck::NothingNewer));
    bench.shop.revoke_and(3, &json!([]), "1.0.0");
    market.refresh().await.unwrap();
    bench.world.up(id).await;
    assert_eq!(pressed(&market, id).await, Ok("1.1.0".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_came_from_a_file_or_a_developer_is_not_updated_behind_the_users_back() {
    let bench = Bench::new();
    let id = "@ann/b";
    let ann = Pen::new(5);
    bench.world.install(id, "quiet", "").await;
    bench.shop.list(1, &[by(&ann, id, vec![bench.release(id, "1.1.0")]), official(B, &[bench.release(B, "1.1.0")])]);
    let folder = bench.world.package(B, "1.0.0", "quiet", "");
    bench.world.kernel.develop(folder).await.unwrap();
    let market = bench.market();
    market.refresh().await.unwrap();
    market.keep_up().await;
    assert_eq!((bench.version(id).as_deref(), bench.version(B).as_deref()), (Some("1.0.0"), Some("1.0.0")));
    let shelf = market.shelf();
    assert_eq!(shelf.items.len(), 1);
    assert!(shelf.items[0].can_update);
    assert_eq!(pressed(&market, id).await, Ok("1.1.0".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_run_on_its_own_and_asks_for_the_text_only_when_the_signature_changed() {
    let bench = Bench::new();
    bench.shop.list(1, &[]);
    let market = bench.market();
    tokio::spawn(Arc::clone(&market).run()).abort();
    market.refresh().await.unwrap();
    market.refresh().await.unwrap();
    assert_eq!((bench.shop.asked("index.v4.json").len(), bench.shop.asked("index.v4.json.sig").len()), (1, 2));
    assert!(bench.told.load(Ordering::SeqCst) >= 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_official_install_honours_the_old_switch() {
    let bench = Bench::new();
    let market = bench.market();
    market.before_first_install(B, false, Vec::new());
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    market.refresh().await.unwrap();
    assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()));
    assert_eq!(bench.world.kernel.status(B), Some(Status::Off { why: Some(Why::User) }));
}
