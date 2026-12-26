use super::*;
use app_market::node::{Failure, Phase, Program, Progress, State};
use app_shell_core::arbiter::{attention::Refused as Declined, desk::Desk, limits::{BODY_MAX, TITLE_MAX}};
use app_shell_ui::Host;
use futures::channel::mpsc::unbounded;
use gpui::TestAppContext;

impl Offers {
    fn ask(&mut self, offer: Offer, now: Option<&str>, lang: Lang) -> Notice {
        self.deliver(offer, now, lang, Some(Reply::Shown))
    }

    fn deliver(&mut self, offer: Offer, now: Option<&str>, lang: Lang, reply: Option<Reply>) -> Notice {
        let mut sent = None;
        self.present(offer, now, lang, |notice| {
            sent = Some(notice);
            reply
        });
        sent.unwrap()
    }
}

fn posted(offer: Offer, folders: &Arc<cleanup::Folders>) -> Offer {
    let (events, mut inbox) = unbounded();
    Told::Read(offer).post(folders, &events);
    let Ok(Event::Offer(Told::Read(offer))) = inbox.try_recv() else { panic!("missing preview") };
    offer
}

fn offer(version: &str) -> Offer {
    package("@a/b", version, None, None).unwrap()
}

fn node(version: &str) -> Offer {
    package("@a/b", version, Some(PluginRuntime::Node), None).unwrap()
}

fn actions(banner: &Banner, lang: Lang) -> (&str, &str) {
    let action = |word: Word| banner.buttons.iter().find(|button| button.label == word.text(lang)).unwrap().action.as_str();
    (action(Word::InstallIt), action(Word::NotNow))
}

#[test]
fn cancelling_discards_the_folder_and_cannot_answer_a_reopened_file() {
    let mut offers = Offers::default();
    let first = offer("1.2.0");
    let place = first.folder();
    let shown = offers.ask(first, None, Lang::En).banner;
    assert_eq!((shown.lane, shown.cause.clone()), (Lane::NeedsYou, Cause::NeedsAnswer));
    assert!(shown.title.contains("Tea") && shown.title.contains("@a/b"));
    assert!(shown.body.contains("Rust plugin 1.2.0") && shown.body.contains("tea.fuyu"));
    assert!(shown.body.contains("Unreviewed") && !shown.body.contains("Node"));
    assert!(is_key(&shown.id));
    let (yes, no) = actions(&shown, Lang::En);
    let close = dismiss_action(&shown).unwrap();
    assert_eq!(close, no);
    assert!(offers.answered(&shown.id, &close).is_none());
    assert!(!place.exists(), "what was not wanted is thrown away");
    assert!(offers.answered(&shown.id, yes).is_none());
    let again = offers.ask(offer("1.2.0"), None, Lang::En).banner;
    assert!(offers.answered(&shown.id, &close).is_none());
    assert!(offers.answered(&shown.id, yes).is_none());
    assert_eq!(offers.answered(&again.id, actions(&again, Lang::En).0).unwrap().version, "1.2.0");
}

#[test]
fn replacing_the_card_never_transfers_consent_even_for_identical_versions() {
    let different = offer("1.0.0");
    std::fs::write(different.folder().join(app_kernel::CODE), "different code").unwrap();
    for next in [offer("2.0.0"), node("1.0.0"), different] {
        let mut offers = Offers::default();
        let prior = offer("1.0.0");
        let (old_folder, wanted) = (prior.folder(), next.folder());
        let first = offers.ask(prior, None, Lang::Zh).banner;
        let second = offers.ask(next, None, Lang::Zh).banner;
        assert_eq!(first.id, second.id);
        assert!(!old_folder.exists());
        let (old_yes, old_no) = actions(&first, Lang::Zh);
        let (yes, no) = actions(&second, Lang::Zh);
        assert_ne!(old_yes, yes);
        assert_ne!(old_no, no);
        for action in [old_yes, old_no, "", "yes", "no", &format!("invalid-{yes}"), &format!("{no} ")] {
            assert!(offers.answered(&first.id, action).is_none());
            assert!(wanted.exists());
        }
        let chosen = offers.answered(&second.id, yes).unwrap();
        assert_eq!(chosen.folder(), wanted);
        assert!(offers.answered(&second.id, yes).is_none());
        assert!(offers.answered(&second.id, no).is_none());
        let third = offers.ask(offer("3.0.0"), None, Lang::Zh).banner;
        assert!(offers.answered(&second.id, yes).is_none());
        assert_eq!(offers.answered(&third.id, actions(&third, Lang::Zh).0).unwrap().version, "3.0.0");
        drop(chosen);
        assert!(!wanted.exists());
    }
}

#[test]
fn each_open_file_has_its_own_answer() {
    let mut offers = Offers::default();
    let first = offers.ask(offer("1.0.0"), None, Lang::Zh).banner;
    let other = named("@a/other", None).unwrap();
    let other_folder = other.folder();
    let second = offers.ask(other, None, Lang::Zh).banner;
    let (yes, _) = actions(&first, Lang::Zh);
    let (_, no) = actions(&second, Lang::Zh);
    assert!(offers.answered(&second.id, yes).is_none());
    assert!(offers.answered(&first.id, no).is_none());
    assert!(other_folder.exists());
    assert!(offers.answered(&second.id, no).is_none());
    assert!(!other_folder.exists());
    assert_eq!(&*offers.answered(&first.id, yes).unwrap().id, "@a/b");
}

#[test]
fn only_the_local_confirmation_supplies_a_matching_cancel_action() {
    let host = crate::plugins::Bridge::new(false).0;
    for lang in [Lang::Zh, Lang::En] {
        for package in [offer("1.0.0"), package("@a/b", "1.0.0", Some(PluginRuntime::Rust), None).unwrap(), node("1.0.0")] {
            let mut offers = Offers::default();
            let mut card = offers.ask(package, None, lang).banner.cleaned();
            let no = actions(&card, lang).1.to_owned();
            assert_eq!(host.dismiss_action(&card), None);
            card.buttons.reverse();
            for button in &mut card.buttons {
                button.label.clear();
            }
            assert_eq!(dismiss_action(&card).as_deref(), Some(no.as_str()));
            assert_eq!(dismiss_action(&Banner { plugin: "@a/b".into(), ..card.clone() }), None);
            assert_eq!(dismiss_action(&Banner { id: "installed tea".into(), ..card.clone() }), None);
            assert_eq!(dismiss_action(&Banner { cause: Cause::Timer, ..card.clone() }), None);
            let next = offers.ask(offer("1.0.0"), None, lang).banner;
            let yes = actions(&next, lang).0;
            let confirm = card.buttons.iter_mut().find(|button| button.action != no).unwrap();
            confirm.action = yes.to_owned();
            assert_eq!(dismiss_action(&card), None);
            card.buttons.retain(|button| button.action == no);
            assert_eq!(dismiss_action(&card), None);
        }
        assert_eq!(dismiss_action(&installed("Tea", true, false, lang).banner), None);
    }
}

#[gpui::test]
fn a_late_close_cannot_close_the_replacement_even_when_only_the_file_changed(cx: &mut TestAppContext) {
    let folders = cx.update(cleanup::Folders::start);
    let mut desk = Desk::default();
    let mut offers = Offers::default();
    let first = posted(offer("1.0.0"), &folders);
    let replaced = first.folder();
    let mut second = posted(offer("1.0.0"), &folders);
    second.file = "other.fuyu".to_owned();
    let wanted = second.folder();
    offers.present(first, None, Lang::Zh, |notice| Some(desk.banner(notice.banner, 0.0).0));
    let old = desk.banners().shown().unwrap().clone();
    let captured = dismiss_action(&old).unwrap();
    offers.present(second, None, Lang::En, |notice| Some(desk.banner(notice.banner, 1.0).0));
    let current = desk.banners().shown().unwrap();
    assert_eq!(current.id, old.id);
    assert_eq!(dismiss_action(&old).as_ref(), Some(&captured));
    assert!(!current.buttons.iter().any(|button| button.action == captured));
    assert!(offers.answered(&old.id, &captured).is_none());
    cx.run_until_parked();
    assert!(!replaced.exists());
    assert!(wanted.exists());
    let close = dismiss_action(current).unwrap();
    assert_eq!(close, actions(current, Lang::En).1);
    assert!(offers.answered(&current.id, &close).is_none());
    cx.run_until_parked();
    assert!(!wanted.exists());
    assert!(offers.answered(&current.id, actions(current, Lang::En).0).is_none());
}

#[gpui::test]
fn losing_the_window_retires_its_questions_and_a_dead_window_cannot_accept_more(cx: &mut TestAppContext) {
    let folders = cx.update(cleanup::Folders::start);
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let host = crate::plugins::Bridge::new(false).0;
    let relay = cx.add_window(move |_, _| {
        Island::new(host, Default::default(), Desk::default(), app_shell_ui::Room { width: 1000.0, height: 700.0 })
    });
    let mut app = relay.update(cx, |_, _, cx| cx.to_async()).unwrap();
    let mut offers = Offers::default();
    let first = posted(node("1.0.0"), &folders);
    let second = posted(named("@a/other", None).unwrap(), &folders);
    let third = posted(named("@a/hidden", None).unwrap(), &folders);
    let paths = [first.folder(), second.folder()];
    let removed = third.folder();
    let mut notices = app_shell_core::arbiter::notices::Notices::default();
    notices.set_source(FUYU, &key(&third.id), Some(false));
    for package in [first, second, third] {
        offers.present(package, None, Lang::Zh, |notice| notify(relay, notice, &mut app));
    }
    let count = |cx: &mut TestAppContext| relay.update(cx, |island, _, _| island.desk().banners().count(FUYU)).unwrap();
    assert_eq!(count(cx), 3);
    relay.update(cx, |island, window, cx| {
        offers.refresh_notices(island, |island| island.configure_notices(notices, Default::default(), window, cx));
    }).unwrap();
    cx.run_until_parked();
    assert!(!removed.exists());
    assert!(paths.iter().all(|path| path.exists()));
    assert_eq!(count(cx), 2);
    offers.lost(relay, &mut app);
    cx.run_until_parked();
    assert_eq!(count(cx), 0);
    assert!(paths.iter().all(|path| !path.exists()));
    relay.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    let late = posted(offer("2.0.0"), &folders);
    let unused = late.folder();
    offers.present(late, None, Lang::En, |notice| notify(relay, notice, &mut app));
    cx.run_until_parked();
    assert!(!unused.exists());
}

#[gpui::test]
fn only_accepted_cards_replace_the_package_held_for_an_answer(cx: &mut TestAppContext) {
    let folders = cx.update(cleanup::Folders::start);
    for accepted in [Reply::Shown, Reply::Queued { ahead: 1 }] {
        let mut offers = Offers::default();
        let first = posted(node("1.0.0"), &folders);
        let wanted = first.folder();
        let shown = offers.deliver(first, None, Lang::En, Some(accepted)).banner;
        for reply in [Some(Reply::Refused(Declined::TooMany)), Some(Reply::Nowhere), None] {
            let other = posted(offer("1.0.0"), &folders);
            let unused = other.folder();
            let refused = offers.deliver(other, None, Lang::Zh, reply).banner;
            assert!(offers.answered(&refused.id, actions(&refused, Lang::Zh).0).is_none());
            assert!(offers.answered(&refused.id, &dismiss_action(&refused).unwrap()).is_none());
            cx.run_until_parked();
            assert!(!unused.exists());
            assert!(wanted.exists());
        }
        let chosen = offers.answered(&shown.id, actions(&shown, Lang::En).0).unwrap();
        assert!(offers.answered(&shown.id, &dismiss_action(&shown).unwrap()).is_none());
        cx.run_until_parked();
        assert_eq!(chosen.folder(), wanted);
        assert!(wanted.exists());
        drop(chosen);
        cx.run_until_parked();
        assert!(!wanted.exists());
    }
}

#[gpui::test]
fn failed_delivery_and_shutdown_release_only_unclaimed_temp_dirs(cx: &mut TestAppContext) {
    let folders = cx.update(cleanup::Folders::start);
    let mut offers = Offers { folders: Arc::downgrade(&folders), ..Offers::default() };
    let (events, inbox) = unbounded();
    drop(inbox);
    let failed = offer("1.0.0");
    let missed = failed.folder();
    Told::Read(failed).post(&folders, &events);
    cx.run_until_parked();
    assert!(!missed.exists());

    let first = offers.ask(posted(offer("1.0.0"), &folders), None, Lang::En).banner;
    let installing = offers.answered(&first.id, actions(&first, Lang::En).0).unwrap();
    let chosen = installing.folder();
    let source = tempfile::tempdir().unwrap();
    let file = source.path().join("tea.fuyu");
    let original = include_bytes!("../../tests/samples/offer/signed.fuyu");
    std::fs::write(&file, original).unwrap();
    let next = posted(read(&file, &market(), Lang::Zh).unwrap(), &folders);
    let waiting = next.folder();
    let queued = offers.deliver(next, None, Lang::Zh, Some(Reply::Queued { ahead: 2 })).banner;
    let (events, inbox) = unbounded();
    let late = node("2.0.0");
    let reading = late.folder();
    Told::Read(late).post(&folders, &events);
    offers.stop();
    offers.stop();
    cx.run_until_parked();
    assert!(!waiting.exists() && !reading.exists());
    assert!(offers.answered(&queued.id, actions(&queued, Lang::Zh).0).is_none());
    assert_eq!(std::fs::read(&file).unwrap(), original.as_slice());
    assert!(chosen.exists());
    drop(inbox);
    drop(installing);
    cx.run_until_parked();
    assert!(!chosen.exists());
}

fn previewed(kernel: &Arc<Kernel>, mut offer: Offer, safe: bool, state: Option<State>) -> Offer {
    offer.preview = preview::Preview::new(kernel, &offer, safe, state);
    offer
}

#[tokio::test]
async fn a_replacement_shows_the_installed_and_incoming_types_even_at_the_same_version() {
    let world = fake::World::new();
    let kernel = &world.kernel;
    let mut offers = Offers::default();
    let now = Some("1.0.0");
    offer("1.0.0").install(kernel, true).await.unwrap();

    let upgrade = previewed(kernel, offer("2.0.0"), false, None);
    let shown = offers.ask(upgrade, now, Lang::En).banner;
    assert!(shown.title.contains("Replace"));
    assert!(shown.body.contains("Rust plugin 1.0.0 → 2.0.0") && !shown.body.contains("Node"));

    let to_node = previewed(kernel, node("1.0.0"), false, Some(State::Missing));
    let shown = offers.ask(to_node, now, Lang::Zh).banner;
    assert!(shown.body.contains("Rust 插件 1.0.0 → Node 插件 1.0.0"));
    assert!(shown.body.contains("下载") && shown.body.contains("未审核"));

    let changed_version = previewed(kernel, node("3.0.0"), false, Some(State::Missing));
    let shown = offers.ask(changed_version, Some("2.0.0"), Lang::En).banner;
    assert!(shown.body.contains("2.0.0 → Node plugin 3.0.0") && !shown.body.contains("Rust"));
    let stale = previewed(kernel, node("2.0.0"), false, Some(State::Missing));
    node("1.0.0").install(kernel, true).await.unwrap();
    let shown = offers.ask(stale, now, Lang::En).banner;
    assert!(!shown.body.contains("Rust") && shown.body.contains("Node plugin 2.0.0"));

    let to_rust = previewed(kernel, offer("2.0.0"), false, None);
    let shown = offers.ask(to_rust, now, Lang::En).banner;
    assert!(shown.body.contains("Node plugin 1.0.0 → Rust plugin 2.0.0"));
    assert!(!shown.body.contains("setup") && !shown.body.contains("download"));
    kernel.close().await;
}

#[tokio::test]
async fn node_setup_is_described_from_the_existing_state_in_both_languages() {
    let world = fake::World::new();
    let ready = State::Ready(Program { path: PathBuf::new(), version: "22".into(), protocol: 1 });
    let busy = State::Downloading(Progress { phase: Phase::Verify, have: 456, all: 789 });
    let mut offers = Offers::default();
    for (safe, state, zh, en) in [
        (false, Some(ready), "复用", "reuse"),
        (false, Some(busy), "正在准备", "Preparing"),
        (false, Some(State::Missing), "确认后", "may download"),
        (false, Some(State::Broken(Failure::Network("offline".into()))), "不确定", "unknown"),
        (false, None, "市场未启动", "Market unavailable"),
        (true, None, "安全模式", "Safe mode"),
    ] {
        for (lang, kind, hint) in [(Lang::Zh, "Node 插件", zh), (Lang::En, "Node plugin", en)] {
            let next = previewed(&world.kernel, node("1.2.3"), safe, state.clone());
            let shown = offers.ask(next, None, lang).banner.cleaned();
            assert!(shown.body.contains(kind) && shown.body.contains(hint), "{shown:?}");
            assert!(shown.body.contains("1.2.3") && !shown.body.contains("Rust"));
            assert!(!shown.body.contains("789") && !shown.body.contains("offline"));
        }
    }
    let old = previewed(&world.kernel, offer("1.2.3"), true, None);
    let shown = offers.ask(old, None, Lang::Zh).banner;
    assert!(shown.body.contains("Rust 插件") && shown.body.contains("停用"));
    assert!(world.kernel.plugins().is_empty());
    world.kernel.close().await;
}

#[tokio::test]
async fn a_long_file_name_keeps_its_ends_without_hiding_the_warning_or_the_change() {
    let world = fake::World::new();
    offer("1.0.0").install(&world.kernel, true).await.unwrap();
    for lang in [Lang::Zh, Lang::En] {
        let mut next = previewed(&world.kernel, node("2.0.0"), false, Some(State::Missing));
        next.title = "Tea茶".repeat(30);
        next.file = format!("茶包{}新.fuyu", "🌿".repeat(170));
        let shown = Offers::default().ask(next, Some("1.0.0"), lang).banner.cleaned();
        assert!(shown.title.chars().count() <= TITLE_MAX && shown.title.contains("@a/b"));
        assert!(shown.body.chars().count() <= BODY_MAX && shown.body.contains("茶包"));
        assert!(shown.body.contains('…') && shown.body.ends_with("新.fuyu"));
        for word in [Word::RustPlugin, Word::NodePlugin, Word::NodeMissing, Word::Unchecked] {
            assert!(shown.body.contains(word.text(lang)), "{shown:?}");
        }
        assert!(shown.body.contains("1.0.0") && shown.body.contains("2.0.0"));
    }
    world.kernel.close().await;
}

#[test]
fn the_official_source_and_the_reason_for_an_unavailable_preview_are_visible() {
    for lang in [Lang::Zh, Lang::En] {
        let shown = Offers::default().ask(signed(), None, lang).banner.cleaned();
        assert!(shown.body.contains(Word::Checked.text(lang)) && shown.body.contains("signed.fuyu"));
        assert!(!shown.body.contains(Word::Unchecked.text(lang)));
        let why = preview::inspect(Path::new("tea.fuyu"), lang, None).err().unwrap();
        let error = unread(&"茶".repeat(200), &why, lang).banner.cleaned();
        assert!(error.body.contains(Word::InstallUnavailable.text(lang)));
    }
}

#[test]
fn only_a_fuyu_file_is_a_package_and_a_broken_one_says_so() {
    assert!(is_package("C:/a/Tea.FUYU") && !is_package("C:/a/tea.zip") && !is_package("fuyu"));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("tea.fuyu");
    std::fs::write(&file, "not a package").unwrap();
    assert_eq!(read(&file, &[], Lang::En).err().unwrap().word, Word::Damaged);
    assert_eq!(read(&folder.path().join("gone.fuyu"), &[], Lang::En).err().unwrap().word, Word::Unreadable);
}

fn sample(name: &str, market: &[Key]) -> Result<Offer, Unfit> {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/offer");
    read(&samples.join(name), market, Lang::En)
}

fn market() -> [Key; 1] {
    [Key { key_id: "64535b77842aa11f".into(), public_key: "G4QP2PoICD8sAXWrOA+7QO6pMqNvc3fQsibH/Z6YPrc=".into() }]
}

fn signed() -> Offer {
    sample("signed.fuyu", &market()).unwrap()
}

fn never() -> Result<(), Stuck> {
    panic!("it is refused before the list is asked")
}

#[test]
fn an_official_plugin_the_market_signed_is_taken_from_a_file() {
    let offer = signed();
    assert_eq!((&*offer.id, offer.version.as_str(), offer.official), ("@fuyu/asks", "1.2.0", true));
    for now in [None, Some("1.1.9"), Some("1.2.0")] {
        offer.fits(now, || Ok(())).unwrap();
    }
}

#[test]
fn an_official_plugin_the_market_did_not_sign_is_not_taken() {
    let own = app_market::market::Place::default().trust.index;
    assert!(!own.is_empty());
    for (name, keys) in [("unsigned.fuyu", &market()[..]), ("signed.fuyu", &own), ("signed.fuyu", &[])] {
        assert_eq!(sample(name, keys).err().unwrap().word, Word::OfficialName, "{name}");
    }
}

#[test]
fn an_official_plugin_that_was_withdrawn_is_not_taken() {
    let why = signed().fits(None, || Err(Stuck::Withdrawn("bad".into()))).unwrap_err();
    assert_eq!(why.word, Word::TakenBack);
}

#[test]
fn an_official_plugin_older_than_the_installed_one_is_not_taken() {
    assert_eq!(signed().fits(Some("1.2.1"), never).unwrap_err().word, Word::Older);
}

#[test]
fn an_official_plugin_waits_until_the_list_of_withdrawn_ones_is_fresh() {
    let why = signed().fits(None, || Err(Stuck::Expired)).unwrap_err();
    assert_eq!(why.word, Word::NotLookedUp);
    assert!(why.word.text(Lang::Zh).starts_with("先联网再装"));
}

#[test]
fn a_plugin_of_somebody_else_is_not_held_to_the_rules_of_official_ones() {
    offer("1.0.0").fits(Some("2.0.0"), never).unwrap();
}

#[test]
fn it_tells_withdrawn_from_not_looked_up() {
    assert_eq!(Unfit::from(Stuck::Withdrawn("bad".into())).word, Word::TakenBack);
    assert_eq!(Unfit::from(Stuck::Expired).word, Word::NotLookedUp);
}

fn named(id: &str, vouched: Option<(&str, &str)>) -> Result<Offer, Unfit> {
    package(id, "9.9.9", None, vouched)
}

fn package(id: &str, version: &str, runtime: Option<PluginRuntime>, vouched: Option<(&str, &str)>) -> Result<Offer, Unfit> {
    let folder = tempfile::tempdir().unwrap();
    let kind = runtime.map(|kind| format!("runtime = \"{}\"\n", kind.as_str())).unwrap_or_default();
    let manifest = format!(
        "{kind}id = \"{id}\"\nversion = \"{version}\"\nlicense = \"MIT\"\nicon = \"i.svg\"\n[title]\nzh = \"茶\"\nen = \"Tea\"\n[summary]\nzh = \"茶\"\nen = \"Tea\"\n"
    );
    std::fs::write(folder.path().join(app_kernel::MANIFEST), manifest).unwrap();
    let entry = if runtime == Some(PluginRuntime::Node) { "plugin.mjs" } else { app_kernel::CODE };
    std::fs::write(folder.path().join(entry), "").unwrap();
    let vouched = vouched.map(|(id, version)| Vouched { id: id.into(), version: version.into() });
    unpacked(folder, vouched.as_ref(), "tea.fuyu".into(), Lang::En)
}

#[tokio::test]
async fn a_new_file_plugin_in_safe_mode_only_runs_after_the_user_turns_it_on() {
    use app_kernel::{Hears, Launch, Launching, Options, Refusal, Runner, Which, Why};

    struct Starts(tokio::sync::mpsc::UnboundedSender<Arc<str>>);

    impl Runner for Starts {
        fn launch(&self, launch: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
            let _ = self.0.send(launch.plugin);
            Box::pin(async { Err(Refusal::Failed("not running real code".into())) })
        }
    }

    let home = tempfile::tempdir().unwrap();
    let (starts, mut started) = tokio::sync::mpsc::unbounded_channel();
    let kernel = Kernel::new(Options {
        home: home.path().to_owned(),
        runner: Arc::new(Starts(starts)),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: tokio::runtime::Handle::current(),
    });
    kernel.start(Which::Nothing).await;
    let offer = named("@a/asks", None).unwrap();
    let off = offer.install(&kernel, true).await.unwrap();
    assert!(off && started.try_recv().is_err());
    assert_eq!(kernel.status(&offer.id), Some(Status::Off { why: Some(Why::User) }));
    for lang in [Lang::Zh, Lang::En] {
        assert_eq!(installed(&offer.title, true, off, lang).banner.body, Word::InstalledOff.text(lang));
    }
    kernel.turn_on(&offer.id).await.unwrap();
    let plugin = tokio::time::timeout(Duration::from_secs(5), started.recv()).await.unwrap();
    assert_eq!(plugin.as_deref(), Some("@a/asks"));
    kernel.close().await;
}

#[test]
fn a_file_with_an_official_name_is_not_even_offered() {
    assert_eq!(&*named("@a/asks", None).unwrap().id, "@a/asks");
    assert!(!named("@a/asks", Some(("@a/asks", "9.9.9"))).unwrap().official);
    for vouched in [None, Some(("@fuyu/other", "9.9.9")), Some(("@fuyu/asks", "9.9.8"))] {
        assert_eq!(named("@fuyu/asks", vouched).err().unwrap().word, Word::OfficialName);
    }
    assert!(named("@fuyu/asks", Some(("@fuyu/asks", "9.9.9"))).unwrap().official);
}
