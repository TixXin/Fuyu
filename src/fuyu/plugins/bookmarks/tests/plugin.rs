use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use bookmarks::page::{INPUT, LIST, PAGE};
use bookmarks::source::{ACTION_COPY_MARKDOWN, ACTION_COPY_URL, ACTION_DETAILS, KEYWORD, ME, SOURCE};
use bookmarks::Bookmarks;
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_search::source::{Asked, FakeSources, Look, Run, SearchSourceV1, Stop, Who};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{EmptyKind, IconSource, Node};
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_base::{Bytes, Content, Error};
use fuyu_system_data::fs::{At, Contents, Edit, Entry, Fs, FsV1, Kind, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, State, Status};
use fuyu_system_input::clipboard::{ClipboardV1, Data, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};

const CARGO: &str = include_str!("../Cargo.toml");
const SAMPLE: &str = include_str!("samples/chrome-bookmarks.json");

#[derive(Clone)]
struct FileEntry {
    bytes: Vec<u8>,
    mtime_ms: Option<i64>,
}

#[derive(Default)]
struct FsState {
    known: KnownDirs,
    files: BTreeMap<String, FileEntry>,
    unreadable: BTreeSet<String>,
    unreachable: BTreeSet<String>,
    reads: BTreeMap<String, usize>,
}

#[derive(Default)]
struct TestFs(Mutex<FsState>);

impl TestFs {
    fn set_known(&self, known: KnownDirs) {
        self.lock().known = known;
    }

    fn put(&self, path: &str, bytes: impl Into<Vec<u8>>, mtime_ms: Option<i64>) {
        let mut state = self.lock();
        state.unreadable.remove(path);
        state.unreachable.remove(path);
        state.files.insert(path.to_owned(), FileEntry { bytes: bytes.into(), mtime_ms });
    }

    fn remove(&self, path: &str) {
        self.lock().files.remove(path);
    }

    fn mark_unreadable(&self, path: &str) {
        self.lock().unreadable.insert(path.to_owned());
    }

    fn mark_unreachable(&self, path: &str) {
        self.lock().unreachable.insert(path.to_owned());
    }

    fn read_count(&self, path: &str) -> usize {
        self.lock().reads.get(path).copied().unwrap_or(0)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FsState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Fs for TestFs {
    fn read(&self, _caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        Box::pin(async move {
            let mut state = self.lock();
            if state.unreadable.contains(&request.path) {
                return Err(Failure::new("denied", "permission denied"));
            }
            let Some(file) = state.files.get(&request.path).cloned() else {
                return Err(Error::not_found(format!("{} missing", request.path)).into());
            };
            if request.offset == 0 {
                *state.reads.entry(request.path.clone()).or_insert(0) += 1;
            }
            let start = file.bytes.len().min(request.offset.try_into().unwrap_or(usize::MAX));
            let wanted = request.length.unwrap_or(u64::MAX);
            let taken = file.bytes[start..].len().min(wanted.try_into().unwrap_or(usize::MAX));
            Ok(Contents { content: Content::Bytes(Bytes(file.bytes[start..start + taken].to_vec())), size: file.bytes.len() as u64 })
        })
    }

    fn write(&self, _caller: Caller, _request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("denied", "bookmarks must never write")) })
    }

    fn edit(&self, _caller: Caller, _request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("denied", "bookmarks must never edit")) })
    }

    fn undo(&self, _caller: Caller, _request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async { Ok(false) })
    }

    fn append(&self, _caller: Caller, _request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("denied", "bookmarks must never append")) })
    }

    fn list(&self, _caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        Box::pin(async move {
            let path = request.path.trim_end_matches('/');
            let prefix = format!("{path}/");
            let state = self.lock();
            let mut entries = BTreeMap::new();
            for key in state.files.keys().chain(state.unreachable.iter()) {
                let Some(rest) = key.strip_prefix(&prefix) else {
                    continue;
                };
                let Some((name, _)) = rest.split_once('/') else {
                    let size = state.files.get(key).map_or(0, |f| f.bytes.len() as u64);
                    let mtime = state.files.get(key).and_then(|f| f.mtime_ms);
                    entries.insert(
                        rest.to_owned(),
                        Entry { name: rest.to_owned(), kind: Kind::File, size, modified_ms: mtime },
                    );
                    continue;
                };
                entries.entry(name.to_owned()).or_insert_with(|| Entry {
                    name: name.to_owned(),
                    kind: Kind::Dir,
                    size: 0,
                    modified_ms: None,
                });
            }
            if entries.is_empty() {
                return Err(Error::not_found(format!("{path} missing")).into());
            }
            Ok(Listing { entries: entries.into_values().collect(), truncated: false })
        })
    }

    fn stat(&self, _caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        Box::pin(async move {
            let state = self.lock();
            let statuses = request
                .paths
                .iter()
                .map(|path| {
                    if state.unreachable.contains(path) {
                        return Status {
                            state: State::Unreachable,
                            kind: None,
                            link: false,
                            size: 0,
                            modified_ms: None,
                            others_can_write: None,
                        };
                    }
                    if let Some(file) = state.files.get(path) {
                        Status {
                            state: State::Present,
                            kind: Some(Kind::File),
                            link: false,
                            size: file.bytes.len() as u64,
                            modified_ms: file.mtime_ms,
                            others_can_write: None,
                        }
                    } else {
                        Status {
                            state: State::Missing,
                            kind: None,
                            link: false,
                            size: 0,
                            modified_ms: None,
                            others_can_write: None,
                        }
                    }
                })
                .collect();
            Ok(statuses)
        })
    }

    fn create_dir(&self, _caller: Caller, _request: At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("denied", "read-only")) })
    }

    fn rename(&self, _caller: Caller, _request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("denied", "read-only")) })
    }

    fn remove(&self, _caller: Caller, _request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("denied", "read-only")) })
    }

    fn trash(&self, _caller: Caller, _request: At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("denied", "read-only")) })
    }

    fn known_dirs(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        Box::pin(async move { Ok(self.lock().known.clone()) })
    }
}

struct World {
    fs: Arc<TestFs>,
    shell: Arc<FakeShellIntegration>,
    clipboard: Arc<FakeClipboard>,
    timer: Arc<FakeTimer>,
    island: Arc<FakeIsland>,
    sources: Arc<FakeSources>,
}

impl World {
    fn windows() -> Self {
        let fs = Arc::new(TestFs::default());
        fs.set_known(KnownDirs {
            home: Some("C:/Users/demo".into()),
            local_data: Some("C:/Users/demo/AppData/Local".into()),
            ..KnownDirs::default()
        });
        Self {
            fs,
            shell: Arc::default(),
            clipboard: Arc::default(),
            timer: Arc::default(),
            island: Arc::default(),
            sources: Arc::default(),
        }
    }

    fn mac() -> Self {
        let fs = Arc::new(TestFs::default());
        fs.set_known(KnownDirs { home: Some("/Users/demo".into()), ..KnownDirs::default() });
        Self {
            fs,
            shell: Arc::default(),
            clipboard: Arc::default(),
            timer: Arc::default(),
            island: Arc::default(),
            sources: Arc::default(),
        }
    }

    fn build(&self, system: &str, locale: &str) -> Fake<Bookmarks> {
        Fake::new()
            .manifest(CARGO)
            .system(system)
            .locale(locale)
            .utc_offset(0)
            .serve::<FsV1>(self.fs.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<SearchSourceV1>(self.sources.clone())
            .start()
    }
}

fn page() -> Surface {
    Surface::page(PAGE)
}

fn json_with(entries: &[(&str, &str, &str)]) -> String {
    let mut children = Vec::new();
    for (guid, name, url) in entries {
        children.push(format!(r#"{{"type":"url","guid":"{guid}","name":"{name}","url":"{url}","date_added":"13370000000000000"}}"#));
    }
    format!(r#"{{"roots":{{"bookmark_bar":{{"type":"folder","name":"Bar","children":[{}]}}}},"version":1}}"#, children.join(","))
}

fn list_groups(fake: &mut Fake<Bookmarks>) -> Vec<(String, String, u32)> {
    let tree = fake.render(&page());
    let mut out = Vec::new();
    if let Node::Stack(stack) = tree {
        for child in stack.children {
            if let Node::List(list) = child {
                out.extend(list.groups.into_iter().map(|g| (g.id, g.title, g.count)));
            }
        }
    }
    out
}

#[test]
fn texts_match_between_zh_and_en() {
    assert_texts(Bookmarks::TEXT);
}

#[test]
fn windows_discovery_groups_browsers_in_fixed_order_and_skips_guest() {
    let world = World::windows();
    world.fs.put("C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks", SAMPLE, Some(100));
    world.fs.put(
        "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Profile 2/Bookmarks",
        json_with(&[("p2", "Same link", "https://fuyu.tix.xin/docs")]),
        Some(101),
    );
    world.fs.put(
        "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Guest Profile/Bookmarks",
        json_with(&[("g1", "Guest secret", "https://guest.example")]),
        Some(102),
    );
    world.fs.put(
        "C:/Users/demo/AppData/Local/Microsoft/Edge/User Data/Default/Bookmarks",
        json_with(&[("e1", "Edge portal", "https://edge.example")]),
        Some(103),
    );
    world.fs.put(
        "C:/Users/demo/AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Bookmarks",
        json_with(&[("b1", "Brave docs", "https://brave.example")]),
        Some(104),
    );

    let mut fake = world.build("windows", "zh-CN");
    fake.show(&page());

    assert_eq!(
        list_groups(&mut fake),
        vec![
            ("chrome".into(), "Chrome".into(), 4),
            ("edge".into(), "Edge".into(), 1),
            ("brave".into(), "Brave".into(), 1),
        ]
    );
    let rows = fake.rows(&page(), LIST, 0, 60);
    assert_eq!(rows.len(), 6);
    assert!(!rows.iter().any(|r| r.id.contains("Guest")));
    assert_eq!(rows.iter().filter(|r| r.id.starts_with("chrome:")).count(), 4);

    let issue = rows.iter().find(|r| r.id == "chrome:Default:b").expect("issue row");
    assert!(matches!(issue.lead.as_deref(), Some(Node::Icon(ic)) if ic.source == IconSource::Name("star".into())));
    let trail_text: Vec<String> = issue.trail.iter().filter_map(|n| if let Node::Text(t) = n { Some(t.plain()) } else { None }).collect();
    assert_eq!(trail_text, vec!["Work"]);
}

#[test]
fn macos_discovery_and_cmd_shortcuts() {
    let world = World::mac();
    world.fs.put("/Users/demo/Library/Application Support/Microsoft Edge/Profile 1/Bookmarks", SAMPLE, Some(200));

    let mut fake = world.build("macos", "en");
    fake.show(&page());

    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows.len(), 3);
    let menu = rows[0].menu.as_ref().expect("row menu");
    let details = menu.find(|item| item.id == "details").expect("details item");
    assert_eq!(details.shortcut, "Cmd+D");
    let copy_md = menu.find(|item| item.id == "copy-markdown").expect("md item");
    assert_eq!(copy_md.shortcut, "Cmd+Shift+C");
}

#[test]
fn empty_no_browser_no_match_and_unsupported_states_in_both_locales() {
    let world = World::windows();
    let mut zh = world.build("windows", "zh-CN");
    zh.show(&page());
    assert!(zh.texts(&page()).iter().any(|t| t == "没找到浏览器书签"));

    let mut en = world.build("windows", "en");
    en.show(&page());
    assert!(en.texts(&page()).iter().any(|t| t == "No browser bookmarks found"));

    let mut linux = world.build("linux", "en");
    linux.show(&page());
    assert!(linux.texts(&page()).iter().any(|t| t == "No browser bookmarks found"));

    world.fs.put(
        "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks",
        r#"{"roots":{"bookmark_bar":{"type":"folder","name":"Bar","children":[]}}}"#,
        Some(10),
    );
    let mut empty_zh = world.build("windows", "zh-CN");
    empty_zh.show(&page());
    assert!(empty_zh.texts(&page()).iter().any(|t| t == "书签栏是空的"));

    let mut empty_en = world.build("windows", "en");
    empty_en.show(&page());
    assert!(empty_en.texts(&page()).iter().any(|t| t == "No bookmarks yet"));

    world.fs.put("C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks", SAMPLE, Some(11));
    let mut search_en = world.build("windows", "en");
    search_en.show(&page());
    search_en.type_into(&page(), INPUT, "zzzz-no-such-bookmark");
    assert!(search_en.texts(&page()).iter().any(|t| t == "No bookmarks match"));
}

#[test]
fn read_errors_show_error_state_and_partial_warning() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    let edge = "C:/Users/demo/AppData/Local/Microsoft/Edge/User Data/Default/Bookmarks";
    world.fs.put(chrome, SAMPLE, Some(10));
    world.fs.mark_unreadable(chrome);

    let mut fake = world.build("windows", "zh-CN");
    fake.show(&page());
    assert!(fake.texts(&page()).iter().any(|t| t == "书签文件读不出来"));

    world.fs.put(edge, json_with(&[("e1", "Edge ok", "https://edge.example")]), Some(20));
    fake.click(&page(), "重试");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("1 个书签文件没读出来")));
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);

    world.fs.put(chrome, SAMPLE, Some(30));
    fake.click(&page(), "重新读取书签");
    assert!(!fake.texts(&page()).iter().any(|t| t.contains("没读出来")));
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 4);
}

#[test]
fn caches_by_mtime_and_drops_cache_when_file_becomes_unreadable() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    let edge = "C:/Users/demo/AppData/Local/Microsoft/Edge/User Data/Default/Bookmarks";
    world.fs.put(chrome, SAMPLE, Some(500));
    world.fs.put(edge, "{corrupt json", Some(600));

    let mut fake = world.build("windows", "zh-CN");
    fake.show(&page());
    assert_eq!(world.fs.read_count(chrome), 1);
    assert_eq!(world.fs.read_count(edge), 1);

    fake.click(&page(), "重新读取书签");
    assert_eq!(world.fs.read_count(chrome), 1);
    assert_eq!(world.fs.read_count(edge), 1);

    world.fs.put(chrome, json_with(&[("n1", "Updated", "https://updated.example")]), Some(501));
    fake.click(&page(), "重新读取书签");
    assert_eq!(world.fs.read_count(chrome), 2);
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);

    world.fs.put(chrome, json_with(&[("n1", "Updated", "https://updated.example")]), Some(502));
    world.fs.mark_unreadable(chrome);
    fake.click(&page(), "重新读取书签");
    assert!(fake.plugin().bookmarks.is_empty());

    world.fs.put(chrome, json_with(&[("n1", "Updated", "https://updated.example")]), Some(501));
    fake.click(&page(), "重新读取书签");
    assert_eq!(world.fs.read_count(chrome), 3);
}

#[test]
fn actions_open_copy_details_and_fallback_when_bookmark_disappears() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    world.fs.put(chrome, SAMPLE, Some(100));

    let mut fake = world.build("windows", "zh-CN");
    fake.show(&page());

    fake.tap(&page(), "chrome:Default:a");
    assert_eq!(world.shell.opened(), vec!["https://fuyu.tix.xin/docs"]);
    assert_eq!(world.island.asked(), vec![None]);

    fake.pick_row(&page(), LIST, &["chrome:Default:b"], "复制链接");
    assert_eq!(world.clipboard.content().text, Some(Data::Inline("https://github.com/TixXin/fuyu/issues".into())));
    assert!(fake.toast(&page(), "copied-1").is_some());
    fake.expire(&page(), "copied-1");
    assert!(fake.toast(&page(), "copied-1").is_none());

    fake.pick_row(&page(), LIST, &["chrome:Default:b"], "复制为 Markdown 链接");
    assert_eq!(
        world.clipboard.content().text,
        Some(Data::Inline("[Issue tracker](https://github.com/TixXin/fuyu/issues)".into()))
    );

    fake.pick_row(&page(), LIST, &["chrome:Default:b"], "查看详情");
    let detail_texts = fake.texts(&page());
    assert!(detail_texts.iter().any(|t| t == "Issue tracker"));
    assert!(detail_texts.iter().any(|t| t == "Work"));
    assert!(detail_texts.iter().any(|t| t.contains("Chrome") && t.contains("Default")));
    assert!(detail_texts.iter().any(|t| t == "2024年12月30日"));
    assert!(!detail_texts.iter().any(|t| t == "查看详情"));

    fake.click(&page(), "在浏览器里打开");
    assert_eq!(world.shell.opened().last().map(String::as_str), Some("https://github.com/TixXin/fuyu/issues"));

    world.fs.put(chrome, json_with(&[("a", "Fuyu docs", "https://fuyu.tix.xin/docs")]), Some(200));
    fake.hide(&page());
    fake.show(&page());
    assert!(fake.plugin().detail.is_none());
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);
}

#[test]
fn virtualized_list_caps_at_300_and_skips_oversized_entries() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    let mut nodes = Vec::new();
    nodes.push(format!(
        r#"{{"type":"url","guid":"giant","name":"Giant","url":"https://giant.example/{}","date_added":"13399999999999999"}}"#,
        "a".repeat(300_000)
    ));
    for i in 0..350 {
        nodes.push(format!(
            r#"{{"type":"url","guid":"k{i}","name":"Bookmark {i}","url":"https://example.com/{i}","date_added":"{}"}}"#,
            13370000000000000_u64 + i as u64 * 1_000_000
        ));
    }
    let body = format!(r#"{{"roots":{{"bookmark_bar":{{"type":"folder","name":"Bar","children":[{}]}}}},"version":1}}"#, nodes.join(","));
    world.fs.put(chrome, body, Some(900));

    let mut fake = world.build("windows", "en");
    fake.show(&page());

    assert_eq!(fake.plugin().fitted.order.len(), 300);
    assert!(fake.plugin().fitted.capped);
    let page1 = fake.rows(&page(), LIST, 0, 60);
    let page5 = fake.rows(&page(), LIST, 240, 300);
    assert_eq!(page1.len(), 60);
    assert_eq!(page5.len(), 60);
    assert!(!page1.iter().any(|r| r.id.ends_with(":giant")));
}

#[test]
fn large_file_loads_and_searches_in_paced_batches() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    let mut nodes = Vec::new();
    for i in 0..2_200 {
        nodes.push(format!(
            r#"{{"type":"url","guid":"id-{i}","name":"Project Documentation Entry Number {i}","url":"https://docs.example.org/sections/guide/article/{i}/index.html","date_added":"13370000000000000"}}"#
        ));
    }
    let body = format!(r#"{{"roots":{{"bookmark_bar":{{"type":"folder","name":"Bar","children":[{}]}}}},"version":1}}"#, nodes.join(","));
    assert!(body.len() > 300_000);
    world.fs.put(chrome, body, Some(777));

    let mut fake = world.build("windows", "en");
    fake.show(&page());

    let waits_after_load = world.timer.waits().len();
    assert!(waits_after_load >= 2, "expected Pace yields while reading/parsing large file, got {waits_after_load}");
    assert_eq!(fake.plugin().bookmarks.len(), 2_200);

    fake.type_into(&page(), INPUT, "article 2199");
    let waits_after_search = world.timer.waits().len();
    assert!(waits_after_search > waits_after_load, "expected Pace yields while searching >2000 bookmarks");
    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "chrome:Default:id-2199");
}

#[test]
fn unified_search_source_registers_answers_and_executes_actions() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    world.fs.put(chrome, SAMPLE, Some(100));

    let mut fake = world.build("windows", "en");
    let sources = world.sources.sources();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].id, SOURCE);
    assert_eq!(sources[0].keyword, KEYWORD);
    assert!(sources[0].asks.is_some());

    world.sources.forget();
    fake.emit(SearchSourceV1::wanted(), &());
    assert_eq!(world.sources.sources().len(), 1);

    let look = Look { query: 7, text: "work tracker".into(), who: vec![Who::new(ME, SOURCE)] };
    fake.emit(SearchSourceV1::asked(), &Asked::Look(look));
    let answers = world.sources.answers();
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].query, 7);
    assert_eq!(answers[0].items.len(), 1);
    assert_eq!(answers[0].items[0].item.id, "chrome:Default:b");

    fake.emit(SearchSourceV1::asked(), &Asked::Stop(Stop { query: 7 }));

    fake.emit(
        SearchSourceV1::run(),
        &Run { run: 1, plugin: ME.into(), source: SOURCE.into(), item: "chrome:Default:a".into(), title: "Fuyu docs".into(), action: String::new(), text: String::new() },
    );
    assert_eq!(world.shell.opened(), vec!["https://fuyu.tix.xin/docs"]);
    assert_eq!(world.sources.ran()[0].problem, None);

    fake.emit(
        SearchSourceV1::run(),
        &Run { run: 2, plugin: ME.into(), source: SOURCE.into(), item: "chrome:Default:b".into(), title: "Issue tracker".into(), action: ACTION_COPY_URL.into(), text: String::new() },
    );
    assert_eq!(world.clipboard.content().text, Some(Data::Inline("https://github.com/TixXin/fuyu/issues".into())));
    assert_eq!(world.sources.ran()[1].message, "Link copied");

    fake.emit(
        SearchSourceV1::run(),
        &Run { run: 3, plugin: ME.into(), source: SOURCE.into(), item: "chrome:Default:b".into(), title: "Issue tracker".into(), action: ACTION_COPY_MARKDOWN.into(), text: String::new() },
    );
    assert_eq!(world.sources.ran()[2].message, "Markdown link copied");

    fake.emit(
        SearchSourceV1::run(),
        &Run { run: 4, plugin: ME.into(), source: SOURCE.into(), item: "chrome:Default:b".into(), title: "Issue tracker".into(), action: ACTION_DETAILS.into(), text: String::new() },
    );
    assert_eq!(world.sources.ran()[3].page, PAGE);
    assert_eq!(fake.plugin().detail.as_deref(), Some("chrome:Default:b"));

    fake.emit(
        SearchSourceV1::run(),
        &Run { run: 5, plugin: ME.into(), source: SOURCE.into(), item: "chrome:Default:missing".into(), title: "Gone".into(), action: String::new(), text: String::new() },
    );
    assert!(world.sources.ran()[4].problem.is_some());
}

#[test]
fn pinned_search_item_works_after_cold_start_and_stop_clears_cache() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    world.fs.put(chrome, SAMPLE, Some(100));

    let mut fake = world.build("windows", "zh-CN");
    fake.emit(
        SearchSourceV1::run(),
        &Run { run: 9, plugin: ME.into(), source: SOURCE.into(), item: "chrome:Default:a".into(), title: "Fuyu docs".into(), action: String::new(), text: String::new() },
    );
    assert_eq!(world.shell.opened(), vec!["https://fuyu.tix.xin/docs"]);

    let state = fake.stop();
    assert_eq!(state, serde_json::json!({}));
    assert!(fake.plugin().bookmarks.is_empty());

    world.fs.remove(chrome);
    world.fs.mark_unreachable(chrome);
    let mut unreachable_fake = world.build("windows", "en");
    unreachable_fake.show(&page());
    assert!(unreachable_fake.texts(&page()).iter().any(|t| t == "Could not read bookmark files"));
}

#[test]
fn open_failure_and_clear_search_work_cleanly() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    world.fs.put(chrome, SAMPLE, Some(100));
    world.shell.refuse(&["/docs"]);

    let mut fake = world.build("windows", "zh-CN");
    fake.show(&page());

    fake.type_into(&page(), INPUT, "fuyu");
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 2);
    fake.tap(&page(), "chrome:Default:a");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("打不开链接")));

    fake.click(&page(), "清空搜索");
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 3);
    assert!(!fake.take_edits().is_empty());
}

#[test]
fn english_detail_view_back_command_and_narrow_wrap_layout() {
    let world = World::windows();
    let chrome = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";
    world.fs.put(chrome, SAMPLE, Some(100));

    let mut fake = world.build("windows", "en");
    fake.show(&page());

    fake.pick_row(&page(), LIST, &["chrome:Default:b"], "Show details");
    let detail_texts = fake.texts(&page());
    assert!(detail_texts.iter().any(|t| t == "Issue tracker"));
    assert!(detail_texts.iter().any(|t| t == "Dec 30, 2024"));
    assert!(detail_texts.iter().any(|t| t == "Open in browser"));
    assert!(detail_texts.iter().any(|t| t == "Copy link"));
    assert!(detail_texts.iter().any(|t| t == "Copy as Markdown link"));
    assert!(!detail_texts.iter().any(|t| t == "Show details"));

    let tree = fake.render(&page());
    if let Node::Stack(root) = tree {
        let wrapped_rows = root
            .children
            .iter()
            .filter(|node| matches!(node, Node::Stack(s) if s.across && s.wrap))
            .count();
        assert!(wrapped_rows >= 2, "detail view top bar and action bar must wrap for narrow windows");
    } else {
        panic!("expected root stack");
    }

    fake.click(&page(), "Back to list");
    assert!(fake.plugin().detail.is_none());
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 3);

    fake.pick_row(&page(), LIST, &["chrome:Default:a"], "Show details");
    assert!(fake.plugin().detail.is_some());
    fake.command("search");
    assert!(fake.plugin().detail.is_none());
}

const CHROME: &str = "C:/Users/demo/AppData/Local/Google/Chrome/User Data/Default/Bookmarks";

fn many(count: usize) -> String {
    let nodes: Vec<String> = (0..count)
        .map(|i| {
            format!(
                r#"{{"type":"url","guid":"id-{i}","name":"Entry {i}","url":"https://docs.example.org/{i}","date_added":"{}"}}"#,
                13_370_000_000_000_000_u64 + i as u64 * 1_000_000
            )
        })
        .collect();
    format!(r#"{{"roots":{{"bookmark_bar":{{"type":"folder","name":"Bar","children":[{}]}}}},"version":1}}"#, nodes.join(","))
}

#[test]
fn a_shrunk_file_read_for_unified_search_leaves_the_hidden_list_in_step() {
    let world = World::windows();
    world.fs.put(CHROME, SAMPLE, Some(100));
    let mut fake = world.build("windows", "en");
    fake.show(&page());
    fake.hide(&page());

    world.fs.put(CHROME, json_with(&[("only", "Only one", "https://only.example")]), Some(200));
    let look = Look { query: 3, text: "only".into(), who: vec![Who::new(ME, SOURCE)] };
    fake.emit(SearchSourceV1::asked(), &Asked::Look(look));

    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "chrome:Default:only");
}

fn rest(fake: &mut Fake<Bookmarks>) -> bool {
    let Some(id) = fake.calls().iter().find(|call| call.service == "timer/v1" && call.method == "wait").map(|call| call.id) else {
        return false;
    };
    fake.reply(id, &());
    true
}

fn waits_for_rows(fake: &mut Fake<Bookmarks>) -> bool {
    let Node::Stack(root) = fake.render(&page()) else { panic!("expected column") };
    root.children.iter().any(|node| matches!(node, Node::Empty(found) if found.kind == EmptyKind::Loading))
}

#[test]
fn a_shrunk_long_list_shows_loading_until_the_new_search_is_done() {
    let world = World::windows();
    world.fs.put(CHROME, many(5_000), Some(100));
    let mut fake = Fake::<Bookmarks>::new()
        .manifest(CARGO)
        .system("windows")
        .locale("en")
        .serve::<FsV1>(world.fs.clone())
        .serve::<SearchSourceV1>(world.sources.clone())
        .start();
    fake.show(&page());
    while rest(&mut fake) {}
    assert_eq!(fake.rows(&page(), LIST, 0, 1)[0].id, "chrome:Default:id-4999");

    world.fs.put(CHROME, many(2_500), Some(200));
    fake.click(&page(), "Reload bookmarks");
    while fake.plugin().bookmarks.len() != 2_500 {
        assert!(rest(&mut fake), "the reload never finished");
    }
    assert!(waits_for_rows(&mut fake));

    while rest(&mut fake) {}
    assert!(!waits_for_rows(&mut fake));
    assert_eq!(fake.rows(&page(), LIST, 0, 1)[0].id, "chrome:Default:id-2499");
}

#[test]
fn every_state_of_the_page_passes_the_shared_checks() {
    for locale in LOCALES {
        let world = World::windows();
        let mut none = world.build("windows", locale);
        none.show(&page());
        none.audit(&page());

        world.fs.put(CHROME, SAMPLE, Some(100));
        world.fs.mark_unreadable(CHROME);
        let mut broken = world.build("windows", locale);
        broken.show(&page());
        broken.audit(&page());

        let world = World::windows();
        world.fs.put(CHROME, SAMPLE, Some(100));
        let mut fake = world.build("windows", locale);
        fake.show(&page());
        fake.audit(&page());
        fake.type_into(&page(), INPUT, "nothing like this");
        fake.audit(&page());
        fake.type_into(&page(), INPUT, "");
        let id = fake.rows(&page(), LIST, 0, 1)[0].id.clone();
        fake.tap(&page(), &id);
        fake.audit(&page());
    }
}

#[test]
fn the_date_added_is_worded_in_the_language_of_the_page() {
    for (locale, menu, date) in [("zh-CN", "查看详情", "2024年12月30日"), ("en", "Show details", "Dec 30, 2024")] {
        let world = World::windows();
        world.fs.put(CHROME, SAMPLE, Some(100));
        let mut fake = world.build("windows", locale);
        fake.show(&page());
        fake.pick_row(&page(), LIST, &["chrome:Default:b"], menu);
        assert!(fake.texts(&page()).iter().any(|text| text == date), "{locale}");
    }
}
