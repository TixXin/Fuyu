use super::*;

fn offer(version: &str) -> Offer {
    Offer { id: "@a/b".into(), title: "Tea".into(), version: version.into(), file: "tea.fuyu".into(), folder: tempfile::tempdir().unwrap(), official: false }
}

#[test]
fn it_says_what_it_is_and_waits_for_a_yes() {
    let mut offers = Offers::default();
    let shown = offers.ask(offer("1.2.0"), Some("1.0.0"), Lang::En).banner;
    assert_eq!((shown.lane, shown.cause.clone()), (Lane::NeedsYou, Cause::NeedsAnswer));
    assert!(shown.title.contains("Tea") && shown.body.contains("@a/b 1.0.0 → 1.2.0") && shown.body.contains("tea.fuyu"), "{shown:?}");
    assert!(is_key(&shown.id));
    let place = offers.0[&shown.id].folder();
    assert!(offers.answered(&shown.id, NO).is_none());
    assert!(!place.exists(), "what was not wanted is thrown away");
    assert!(offers.answered(&shown.id, YES).is_none(), "an answer counts once");
    offers.ask(offer("1.2.0"), None, Lang::En);
    assert_eq!(offers.answered(&shown.id, YES).unwrap().version, "1.2.0");
}

#[test]
fn a_newer_file_of_the_same_plugin_takes_the_place_of_the_older() {
    let mut offers = Offers::default();
    let first = offers.ask(offer("1.0.0"), None, Lang::Zh).banner.id;
    assert_eq!(offers.ask(offer("2.0.0"), None, Lang::Zh).banner.id, first);
    assert_eq!(offers.answered(&first, YES).unwrap().version, "2.0.0");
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
    let folder = tempfile::tempdir().unwrap();
    let manifest = format!(
        "id = \"{id}\"\nversion = \"9.9.9\"\nlicense = \"MIT\"\nicon = \"i.svg\"\n[title]\nzh = \"甲\"\nen = \"A\"\n[summary]\nzh = \"甲\"\nen = \"A\"\n"
    );
    std::fs::write(folder.path().join(app_kernel::MANIFEST), manifest).unwrap();
    std::fs::write(folder.path().join(app_kernel::CODE), "").unwrap();
    let vouched = vouched.map(|(id, version)| Vouched { id: id.into(), version: version.into() });
    unpacked(folder, vouched.as_ref(), "asks.fuyu".into(), Lang::En)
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
