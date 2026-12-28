use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, News, Options, Patience, Runner, Running};
use fuyu_api::{Inbound, Outbound, Ready as PluginReady, raw, read_batch};
use fuyu_contracts_island::Handed;
use serde_json::Value;

use super::*;
use crate::words::Lang;

struct MapLookup {
    links: HashMap<String, Choice>,
    files: HashMap<String, Vec<Choice>>,
}

impl Lookup for MapLookup {
    fn link(&self, link: &str) -> Option<Choice> {
        let rest = link.get(..7).filter(|h| h.eq_ignore_ascii_case("fuyu://")).map(|_| &link[7..])?;
        let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
        let path = rest.split_once('?').map_or(rest, |(before, _)| before).trim_end_matches('/').to_lowercase();
        self.links.get(&path).cloned()
    }

    fn files(&self, name: &str) -> Vec<Choice> {
        let lower = name.to_lowercase();
        self.files.iter().filter(|(suffix, _)| lower.ends_with(suffix.as_str()))
            .flat_map(|(_, hits)| hits.iter().cloned()).collect()
    }
}

fn actions_lookup() -> MapLookup {
    let hit = Choice {
        plugin: Arc::from("@a/actions"),
        command: "import".into(),
        package: Weak::new(),
        name: Words::default(),
        title: Words::default(),
    };
    MapLookup {
        links: HashMap::from([("action/import".into(), hit.clone())]),
        files: HashMap::from([(".fuyuaction".into(), vec![hit.clone()]), (".fuyu-action.json".into(), vec![hit])]),
    }
}

#[test]
fn reads_valid_utf8_files_and_rejects_directories_large_and_binary_files() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("demo.fuyuaction");
    fs::write(&good, "\u{feff}{\"format\":1}").unwrap();
    assert_eq!(
        read_file(&good),
        Ok(Handed::file("demo.fuyuaction".into(), "{\"format\":1}".into()))
    );

    let folder = dir.path().join("dir.fuyuaction");
    fs::create_dir(&folder).unwrap();
    assert_eq!(read_file(&folder), Err(Reason::NotAFile));

    let big = dir.path().join("big.fuyuaction");
    fs::write(&big, vec![b'a'; MAX_FILE_BYTES + 1]).unwrap();
    assert_eq!(read_file(&big), Err(Reason::TooLarge));

    let exact = dir.path().join("exact.fuyuaction");
    fs::write(&exact, vec![b'a'; MAX_FILE_BYTES]).unwrap();
    assert!(matches!(read_file(&exact), Ok(Handed::File { name, text, .. }) if name == "exact.fuyuaction" && text.len() == MAX_FILE_BYTES));

    let bad_utf8 = dir.path().join("bin.fuyuaction");
    fs::write(&bad_utf8, [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(read_file(&bad_utf8), Err(Reason::NotUtf8));

    let missing = dir.path().join("gone.fuyuaction");
    assert_eq!(read_file(&missing), Err(Reason::Unreadable));
}

#[test]
fn startup_items_wait_for_plugins_up_to_eight_and_timeout_after_ten_seconds() {
    let t0 = Instant::now();
    let mut router = Router::new(t0);
    let files: Vec<PathBuf> = (1..=10).map(|n| PathBuf::from(format!("C:/tmp/a{n}.fuyuaction"))).collect();
    let out = router.take(vec![], files, None, t0);
    assert!(out.ready.is_empty());
    assert_eq!(out.failed.len(), 2);
    assert!(notices(&out.failed, Lang::Zh).iter().all(|told| told.banner.body.contains("一次打开得太多了")));
    assert_eq!(out.logs.len(), 2);
    assert!(out.logs.iter().all(|line| line.contains("startup queue full")));
    assert_eq!(router.next_deadline(), Some(t0 + WAIT_PLUGINS));

    let lookup = actions_lookup();
    let delivered = router.retry(&lookup, t0 + Duration::from_secs(1));
    assert_eq!(delivered.ready.len(), MAX_PENDING);
    assert!(delivered.failed.is_empty());
    assert_eq!(router.next_deadline(), None);
    let names: Vec<String> = delivered
        .ready
        .iter()
        .map(|ready| match &ready.item {
            Item::File(path) => file_name(path),
            Item::Link(_) => panic!("expected file"),
        })
        .collect();
    assert_eq!(names, (1..=8).map(|n| format!("a{n}.fuyuaction")).collect::<Vec<_>>());

    let out = router.take(vec!["fuyu://unknown/thing?secret=topsecret123".into()], vec![], None, t0);
    assert!(out.ready.is_empty() && out.failed.is_empty());
    let still = router.expire(Some(&lookup), t0 + WAIT_PLUGINS - Duration::from_millis(1));
    assert!(still.failed.is_empty() && router.next_deadline().is_some());
    let timed = router.expire(Some(&lookup), t0 + WAIT_PLUGINS);
    assert_eq!(timed.failed.len(), 1);
    assert_eq!(timed.logs.len(), 1);
    assert!(!timed.logs[0].contains("topsecret123") && !timed.logs[0].contains("unknown/thing"), "{}", timed.logs[0]);
    let zh = notice(&timed.failed[0], Lang::Zh).banner;
    let en = notice(&timed.failed[0], Lang::En).banner;
    assert!(!zh.title.is_empty() && !zh.body.is_empty() && zh.title != en.title);
    assert!(!zh.body.contains("topsecret123") && !en.body.contains("topsecret123"));
}

#[test]
fn rate_limits_links_to_five_per_second_and_never_logs_link_content() {
    let t0 = Instant::now();
    let mut router = Router::new(t0 - WAIT_PLUGINS);
    let lookup = actions_lookup();
    let links: Vec<String> = (1..=7).map(|n| format!("fuyu://action/import?d=secret_payload_{n}")).collect();
    let out = router.take(links, vec![], Some(&lookup), t0);
    assert_eq!(out.ready.len(), 5);
    assert!(out.failed.is_empty());
    assert_eq!(out.logs.len(), 2);
    for line in &out.logs {
        assert!(line.contains("rate limited"), "{line}");
        assert!(!line.contains("secret_payload") && !line.contains("fuyu://") && !line.contains("action/import"), "{line}");
    }

    let again = router.take(vec!["fuyu://action/import?d=secret_after".into()], vec![], Some(&lookup), t0 + Duration::from_secs(1));
    assert_eq!(again.ready.len(), 1);
    assert!(again.logs.is_empty());
}

#[test]
fn unknown_link_and_file_fail_with_safe_logs_and_bilingual_banners() {
    let t0 = Instant::now();
    let mut router = Router::new(t0 - WAIT_PLUGINS);
    let lookup = actions_lookup();
    let out = router.take(
        vec!["fuyu://nobody/handles?token=VERY_SECRET".into()],
        vec![PathBuf::from("C:/Users/alice/private/readme.txt")],
        Some(&lookup),
        t0,
    );
    assert!(out.ready.is_empty());
    assert_eq!(out.failed.len(), 2);
    assert_eq!(out.logs.len(), 2);
    for line in &out.logs {
        assert!(!line.contains("VERY_SECRET") && !line.contains("nobody/handles") && !line.contains("alice") && !line.contains("readme.txt"), "{line}");
    }
    let link_zh = notice(&out.failed[0], Lang::Zh).banner;
    let link_en = notice(&out.failed[0], Lang::En).banner;
    assert_eq!(link_zh.title, "这个链接打不开");
    assert_eq!(link_en.title, "This link cannot be opened");
    let file_zh = notice(&out.failed[1], Lang::Zh).banner;
    let file_en = notice(&out.failed[1], Lang::En).banner;
    assert!(file_zh.body.contains("readme.txt") && !file_zh.body.contains("alice"));
    assert!(file_en.body.contains("readme.txt") && !file_en.body.contains("alice"));
}

#[test]
fn what_comes_while_the_first_plugins_install_waits_even_when_the_kernel_is_up() {
    let begun = Instant::now();
    let mut router = Router::new(begun);
    let nobody = MapLookup { links: HashMap::new(), files: HashMap::new() };
    let link = || vec!["fuyu://action/import?d=a".to_owned()];

    let early = router.take(link(), vec![], Some(&nobody), begun + Duration::from_secs(3));
    assert!(early.ready.is_empty() && early.failed.is_empty(), "{early:?}");
    let installed = router.retry(&actions_lookup(), begun + Duration::from_secs(4));
    assert_eq!(installed.ready.len(), 1);

    let late = router.take(link(), vec![], Some(&nobody), begun + WAIT_PLUGINS);
    assert_eq!(late.failed, [Failed::Link { index: 2, why: Reason::NoHandler }]);
}

#[test]
fn what_waited_goes_out_before_what_comes_later() {
    let begun = Instant::now();
    let mut router = Router::new(begun);
    let file = |name: &str| vec![PathBuf::from(name)];
    router.take(vec![], file("first.fuyuaction"), None, begun);
    let out = router.take(vec![], file("second.fuyuaction"), Some(&actions_lookup()), begun + Duration::from_secs(1));
    let order: Vec<u64> = out.ready.iter().map(|ready| ready.index).collect();
    assert_eq!(order, [1, 2]);
    assert_eq!(router.next_deadline(), None);
}

#[test]
fn many_that_cannot_be_opened_are_told_in_one_banner() {
    let failed = |many: u64| -> Vec<Failed> { (1..=many).map(|index| Failed::File { index, name: format!("f{index}.txt"), why: Reason::NoHandler }).collect() };
    assert_eq!(notices(&failed(3), Lang::Zh).len(), 3);
    for lang in [Lang::Zh, Lang::En] {
        let told = notices(&failed(200), lang);
        assert_eq!(told.len(), 1);
        assert!(told[0].banner.title.contains("200"), "{}", told[0].banner.title);
    }
}

type Received = Arc<Mutex<Vec<(String, Option<Value>)>>>;

struct RecordingPlugin {
    received: Received,
    hears: Arc<dyn Hears>,
}

impl Running for RecordingPlugin {
    fn turn(&self, _messages: u32, batch: Vec<u8>) {
        let mut out = Vec::new();
        for message in read_batch::<Inbound>(&batch) {
            match message.unwrap() {
                Inbound::Start(start) => {
                    let body = raw(&PluginReady::new(Vec::new())).unwrap();
                    out.push(Outbound::Done { id: start.id, body });
                }
                Inbound::Command { id, command, input } => {
                    self.received.lock().unwrap().push((command, input));
                    out.push(Outbound::Done { id, body: raw(&()).unwrap() });
                }
                Inbound::Stop { id } => {
                    out.push(Outbound::Done { id, body: raw(&Value::Null).unwrap() });
                }
                _ => {}
            }
        }
        if !out.is_empty() {
            let reply = serde_json::to_vec(&out).unwrap();
            self.hears.answer(reply, true);
        }
    }

    fn stop(&self) {}
}

struct RecordingRunner {
    received: Received,
}

impl Runner for RecordingRunner {
    fn available(&self, runtime: fuyu_api::PluginRuntime) -> bool {
        app_kernel::supports_runtime(runtime)
    }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let received = Arc::clone(&self.received);
        Box::pin(async move { Ok(Arc::new(RecordingPlugin { received, hears }) as Arc<dyn Running>) })
    }
}

#[test]
fn a_startup_item_and_a_choice_keep_the_original_receiver_when_the_list_changes() {
    use fuyu_api::PluginRuntime::{self, Node, Rust};
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let received: Received = Arc::default();
    let opened = Arc::new(Mutex::new(Vec::new()));
    let seen = opened.clone();
    let kernel = Arc::new(Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(RecordingRunner { received: received.clone() }),
        tells: Arc::new(move |news| match news {
            News::Open { plugin, page, by_user } => seen.lock().unwrap().push((plugin, page, by_user)),
            News::OpenWindow { .. } => panic!("unexpected window"),
            _ => {}
        }),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    }));
    let install = |id: &str, kind: PluginRuntime, title: &str| {
        let pkg = dir.path().join(kind.as_str());
        fs::create_dir_all(&pkg).unwrap();
        let entry = if kind == Rust { "plugin.wasm" } else { "plugin.mjs" };
        fs::write(pkg.join(entry), "fixture").unwrap();
        fs::write(pkg.join("plugin.toml"), format!(r#"
id = "{id}"
version = "1.0.0"
runtime = "{}"
license = "MIT"
icon = "i.svg"
title = {{ zh = "同名", en = "{title}" }}
summary = {{ zh = "示例", en = "Example" }}
points = [{{ kind = "island.page/v2", id = "main", title = {{ zh = "页", en = "Page" }} }}]
commands = [{{ id = "take", title = {{ zh = "打开", en = "Open" }}, opens_island = true, view = "main", opens_files = [".note"], opens_links = ["note/open"] }}]
"#, kind.as_str())).unwrap();
        runtime.block_on(kernel.install(pkg, false, Patience::User)).unwrap();
    };
    let (tx, rx) = mpsc::channel();
    let mut hander = Hander {
        router: Router::new(Instant::now()), waiting: VecDeque::new(), asking: None, queue: Some(tx),
    };
    let path = dir.path().join("private.note");
    fs::write(&path, "内容").unwrap();
    let file = path.to_str().unwrap().to_owned();
    let link = "fuyu://note/open?d=private";
    assert!(hander.take(vec![link.into()], vec![file.clone()], None).is_empty());
    install("@a/first", Rust, "Same");
    assert!(hander.retry(kernel.clone()).is_empty());
    let direct_link = rx.try_recv().unwrap();
    let direct_file = rx.try_recv().unwrap();
    install("@b/second", Node, "Same");
    assert!(hander.take(vec![], vec![file.clone(); 3], Some(kernel.clone())).is_empty());
    let buttons = hander.choice(Lang::Zh).unwrap().banner.buttons;
    assert_eq!(buttons.len(), 2);
    assert!(buttons[0].label.ends_with("同名 · 打开 · @a/first"));
    assert!(buttons[1].label.ends_with("同名 · 打开 · @b/second"));
    runtime.block_on(kernel.uninstall("@a/first", false)).unwrap();
    assert_eq!(kernel.commands_for_file(&file), [(Arc::from("@b/second"), "take".into())]);
    hander.choose(3, Some(1));
    let second = rx.try_recv().unwrap();
    install("@a/first", Rust, "Replacement");
    let again = hander.choice(Lang::En).unwrap().banner.buttons;
    assert!(again[0].label.ends_with("Same · Open · @a/first"));
    hander.choose(4, Some(0));
    let stale = rx.try_recv().unwrap();
    assert!(hander.choice(Lang::Zh).is_some());
    hander.cancel_choice();
    hander.choose(5, Some(1));
    assert!(rx.try_recv().is_err());
    for job in [direct_link, direct_file, stale] {
        let index = job.ready.index;
        let kind = job.ready.item.kind();
        let (failed, line) = deliver_one(&job.kernel, job.ready).unwrap_err();
        assert_eq!(failed.index(), index);
        assert_eq!(line, log_line(index, kind, Reason::CommandFailed));
        assert!(!line.contains("private") && !line.contains("内容") && !line.contains("fuyu://"));
        for lang in [Lang::Zh, Lang::En] {
            let body = notice(&failed, lang).banner.body;
            assert!(body.contains(Word::HandlerFailed.text(lang)));
            assert!(!body.contains(&file) && !body.contains(link));
        }
    }
    assert!(opened.lock().unwrap().is_empty() && received.lock().unwrap().is_empty());
    deliver_one(&second.kernel, second.ready).unwrap();
    assert_eq!(*opened.lock().unwrap(), [(Arc::from("@b/second"), "main".into(), true)]);
    assert_eq!(*received.lock().unwrap(), [("take".into(), Some(serde_json::json!({
        "handed": "file", "name": "private.note", "text": "内容",
    })))]);
    opened.lock().unwrap().clear();
    received.lock().unwrap().clear();
    let mut earlier = kernel.files(&file);
    earlier.reverse();
    let lookup = MapLookup {
        links: HashMap::new(),
        files: HashMap::from([(".note".into(), earlier)]),
    };
    let out = hander.router.take(vec![], vec![path], Some(&lookup), Instant::now());
    assert!(hander.finish(Some(&kernel), out).is_empty());
    let buttons = hander.choice(Lang::Zh).unwrap().banner.buttons;
    let live = kernel.commands_for_file(&file);
    assert_eq!(live.len(), 2);
    assert!(buttons[0].label.ends_with(&*live[1].0));
    assert!(buttons[1].label.ends_with(&*live[0].0));
    hander.choose(6, Some(0));
    let chosen = rx.try_recv().unwrap();
    deliver_one(&chosen.kernel, chosen.ready).unwrap();
    assert_eq!(*opened.lock().unwrap(), [(live[1].0.clone(), "main".into(), true)]);
    assert_eq!(received.lock().unwrap().len(), 1);
    runtime.block_on(kernel.close());
}

#[test]
fn delivers_multiple_files_and_links_in_order_and_opens_the_island_page() {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let received: Received = Arc::default();
    let opened: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen_open = Arc::clone(&opened);
    let kernel = Arc::new(Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(RecordingRunner { received: Arc::clone(&received) }),
        tells: Arc::new(move |news| {
            if let News::Open { plugin, page, .. } = news {
                seen_open.lock().unwrap().push(format!("{plugin}/{page}"));
            }
        }),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    }));

    let t0 = Instant::now();
    let mut router = Router::new(t0);
    let file_paths: Vec<PathBuf> = [1, 2, 3]
        .iter()
        .map(|n| {
            let path = dir.path().join(format!("item-{n}.fuyuaction"));
            fs::write(&path, format!("{{\"n\":{n}}}")).unwrap();
            path
        })
        .collect();
    let boot = router.take(vec!["fuyu://action/import?d=first".into()], file_paths, None, t0);
    assert!(boot.ready.is_empty() && boot.failed.is_empty());

    let pkg = dir.path().join("pkg");
    fs::create_dir_all(&pkg).unwrap();
    let manifest = r#"
id = "@a/receiver"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = { zh = "收", en = "Recv" }
summary = { zh = "收", en = "Recv" }
points = [{ kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } }]
commands = [{ id = "import", title = { zh = "导", en = "Import" }, opens_island = true, view = "main", opens_links = ["action/import"], opens_files = [".fuyuaction"] }]
"#;
    fs::write(pkg.join("plugin.toml"), manifest).unwrap();
    fs::write(pkg.join("plugin.wasm"), "x").unwrap();
    runtime.block_on(kernel.install(pkg, false, Patience::User)).unwrap();

    let after = router.retry(&*kernel, t0 + Duration::from_secs(1));
    assert_eq!(after.ready.len(), 4);
    for ready in after.ready {
        deliver_one(&kernel, ready).unwrap();
    }

    let got = received.lock().unwrap().clone();
    assert_eq!(got.len(), 4);
    let parsed: Vec<Handed> = got
        .into_iter()
        .map(|(cmd, input)| {
            assert_eq!(cmd, "import");
            serde_json::from_value(input.unwrap()).unwrap()
        })
        .collect();
    assert_eq!(
        parsed,
        [
            Handed::link("fuyu://action/import?d=first".into()),
            Handed::file("item-1.fuyuaction".into(), "{\"n\":1}".into()),
            Handed::file("item-2.fuyuaction".into(), "{\"n\":2}".into()),
            Handed::file("item-3.fuyuaction".into(), "{\"n\":3}".into()),
        ]
    );
    assert_eq!(opened.lock().unwrap().as_slice(), ["@a/receiver/main"; 4]);
    runtime.block_on(kernel.close());
}

#[test]
fn hander_worker_reads_and_delivers_multiple_files_sequentially_off_the_main_thread() {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let received: Arc<Mutex<Vec<Handed>>> = Arc::default();
    let raw_received: Received = Arc::default();
    let kernel = Arc::new(Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(RecordingRunner { received: Arc::clone(&raw_received) }),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    }));
    let pkg = dir.path().join("pkg");
    fs::create_dir_all(&pkg).unwrap();
    let manifest = r#"
id = "@a/receiver"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = { zh = "收", en = "Recv" }
summary = { zh = "收", en = "Recv" }
commands = [{ id = "import", title = { zh = "导", en = "Import" }, opens_files = [".fuyuaction", ".fuyu"] }]
"#;
    fs::write(pkg.join("plugin.toml"), manifest).unwrap();
    fs::write(pkg.join("plugin.wasm"), "x").unwrap();
    runtime.block_on(kernel.install(pkg, false, Patience::User)).unwrap();

    let files: Vec<String> = [1, 2, 3]
        .iter()
        .map(|n| {
            let path = dir.path().join(format!("seq-{n}.fuyuaction"));
            fs::write(&path, format!("{{\"seq\":{n}}}")).unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect();
    let plugin_pkg = dir.path().join("auto.fuyu");
    fs::write(&plugin_pkg, "not-handed-to-plugin").unwrap();
    let mut all_files = files;
    all_files.push(plugin_pkg.to_string_lossy().into_owned());

    let (tx, _rx) = futures::channel::mpsc::unbounded();
    let mut hander = Hander::new(tx, Instant::now() - WAIT_PLUGINS);
    let failed = hander.take(vec![], all_files, Some(Arc::clone(&kernel)));
    assert_eq!(failed.len(), 1);
    drop(hander);

    let deadline = Instant::now() + Duration::from_secs(5);
    while raw_received.lock().unwrap().len() < 3 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    for (cmd, input) in raw_received.lock().unwrap().iter() {
        assert_eq!(cmd, "import");
        received.lock().unwrap().push(serde_json::from_value(input.clone().unwrap()).unwrap());
    }
    assert_eq!(
        *received.lock().unwrap(),
        [
            Handed::file("seq-1.fuyuaction".into(), "{\"seq\":1}".into()),
            Handed::file("seq-2.fuyuaction".into(), "{\"seq\":2}".into()),
            Handed::file("seq-3.fuyuaction".into(), "{\"seq\":3}".into()),
        ]
    );
    assert_eq!(kernel.plugins().len(), 1, "opening a .fuyu file never auto-installs a plugin");
    runtime.block_on(kernel.close());
}

#[test]
fn choosing_one_command_consumes_the_whole_offer_and_never_retries_another_target() {
    use fuyu_api::{Caller, Failure};
    use fuyu_contracts_plugins::{
        intents::{Dispatch, Find, IntentsV1, Kind, Payload},
        services::{Phase, ServicesV1},
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let received: Received = Arc::default();
    let kernel = Arc::new(Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(RecordingRunner { received: received.clone() }),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    }));
    app_system_all::plugins(&kernel).unwrap();
    let services = kernel.service::<ServicesV1>();
    let intents = kernel.service::<IntentsV1>();
    let caller = || Caller::of(&Arc::from("@a/send"));
    let find = Find { kind: Kind::Files, count: 2 };
    let names = || vec!["intents/v1".to_owned(), "only-used/v1".to_owned()];
    runtime.block_on(async {
        let initial = services.resolve(caller(), names()).await.unwrap();
        assert_eq!(initial[0].phase, Phase::Ready);
        assert_eq!(initial[0].provider.as_deref(), Some("fuyu"));
        assert!(intents.find(caller(), find).await.unwrap().is_empty());
        for name in ["one", "two"] {
            let pkg = dir.path().join(name);
            fs::create_dir_all(&pkg).unwrap();
            let text = r#"
id = "@a/NAME"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = { zh = "收", en = "Recv" }
summary = { zh = "收", en = "Recv" }
uses = ["only-used/v1"]
commands = [{ id = "NAME", title = { zh = "导", en = "Import" }, opens_files = [".note"], accepts = ["files"] }]
"#;
            fs::write(pkg.join("plugin.toml"), text.replace("NAME", name)).unwrap();
            fs::write(pkg.join("plugin.wasm"), "x").unwrap();
            let id = kernel.install(pkg, false, Patience::User).await.unwrap();
            kernel.command(&id, name, None).await.unwrap();
        }
        received.lock().unwrap().clear();
        let status = services.resolve(caller(), names()).await.unwrap();
        assert_eq!(status[1].phase, Phase::Missing);
        assert!(intents.find(caller(), Find { count: 0, ..find }).await.is_err());
        let targets = intents.find(caller(), find).await.unwrap();
        assert_eq!(targets.len(), 2);
        let payload = Payload::Files(vec!["b.note".into(), "a.note".into()]);
        let mut request = Dispatch { target: targets[1].clone(), payload: payload.clone() };
        let wrong = Dispatch { payload: Payload::Files(vec!["only.note".into()]), ..request.clone() };
        assert!(intents.dispatch(caller(), wrong).await.unwrap_err().is(Failure::BAD_PARAMS));
        assert_eq!(intents.dispatch(caller(), request.clone()).await.unwrap().command, targets[1].command);
        request.target = targets[0].clone();
        assert!(intents.dispatch(caller(), request.clone()).await.is_err());
        assert_eq!(received.lock().unwrap().as_slice(), [
            (targets[1].command.clone(), Some(serde_json::json!({"files":["b.note","a.note"]})))
        ]);
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let mut hander = Hander::new(tx, Instant::now());
        assert!(hander.take(Vec::new(), vec!["x.note".into()], Some(kernel.clone())).is_empty());
        assert_eq!(hander.choice(Lang::Zh).unwrap().banner.buttons.len(), 2);
        hander.cancel_choice();
        hander.choose(1, Some(0));
        assert!(hander.waiting.is_empty());
        let offered = intents.find(caller(), find).await.unwrap();
        assert_eq!(offered.len(), 2);
        assert_eq!(offered[0].ticket, offered[1].ticket);
        let independent = intents.find(caller(), find).await.unwrap();
        request.target = offered[0].clone();
        kernel.uninstall(&request.target.plugin, false).await.unwrap();
        let mut forged = request.clone();
        forged.target.command = "never-offered".into();
        assert!(intents.dispatch(caller(), forged).await.unwrap_err().is(Failure::BAD_PARAMS));
        assert!(intents.dispatch(caller(), request.clone()).await.unwrap_err().is(Failure::PEER_GONE));
        request.target = offered[1].clone();
        assert!(intents.dispatch(caller(), request).await.unwrap_err().is(Failure::PEER_GONE));
        assert_eq!(received.lock().unwrap().len(), 1);
        let remaining = independent.into_iter().find(|target| target.plugin == offered[1].plugin).unwrap();
        let send = Dispatch { target: remaining, payload };
        assert_eq!(intents.dispatch(caller(), send).await.unwrap().plugin, offered[1].plugin);
        assert_eq!(received.lock().unwrap().len(), 2);
        kernel.close().await;
    });
}
