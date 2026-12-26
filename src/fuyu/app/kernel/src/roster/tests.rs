use super::*;
use std::fs;

fn entry(version: &str) -> Entry {
    Entry {
        runtime: PluginRuntime::Rust,
        version: version.into(),
        folder: format!("x/{version}"),
        official: false,
        market: false,
        market_digest: None,
        developer: None,
        off: None,
        since: 0,
        updating: None,
        extra: BTreeMap::new(),
    }
}

fn with(ids: &[&str]) -> (tempfile::TempDir, Roster) {
    let home = tempfile::tempdir().unwrap();
    let (mut roster, loaded) = Roster::load(home.path().join("roster.json"));
    assert_eq!(loaded, Loaded::Fresh);
    for id in ids {
        roster.plugins.insert((*id).to_owned(), entry("1.0.0"));
        roster.join("todos/v1", None, id);
    }
    (home, roster)
}

#[test]
fn an_old_entry_is_rust_and_an_unknown_runtime_is_never_enabled() {
    let bytes = br#"{"plugins":{
        "@a/old":{"version":"1.0.0","folder":"old"},
        "@a/node":{"version":"1.0.0","folder":"node","runtime":"node"},
        "@a/other":{"version":"1.0.0","folder":"other","runtime":"other"}
    }}"#;
    let roster = parse(bytes).unwrap();
    assert_eq!(roster.plugins["@a/old"].runtime, PluginRuntime::Rust);
    assert!(roster.on("@a/old"));
    assert_eq!(roster.plugins["@a/node"].runtime, PluginRuntime::Node);
    assert!(roster.on("@a/node"));
    assert!(!roster.on("@a/other"));
    assert_eq!(roster.skipped(), ["@a/other"]);
}

#[test]
fn the_first_one_installed_answers_until_the_user_chooses() {
    let (_home, mut roster) = with(&["@z/first", "@a/second"]);
    assert_eq!(
        roster.holder("todos/v1", false),
        Holder::Plugin("@z/first".into())
    );
    assert!(roster.choose("todos/v2", "@a/second"));
    assert_eq!(
        roster.holder("todos/v1", false),
        Holder::Plugin("@a/second".into())
    );
    assert!(!roster.choose("todos/v1", "@a/unknown"));
    assert_eq!(roster.holder("mail/v1", false), Holder::Nobody);
}

#[test]
fn nobody_takes_over_silently_when_the_holder_is_off_or_gone() {
    let (_home, mut roster) = with(&["@a/one", "@a/two"]);
    roster.plugins.get_mut("@a/one").unwrap().off = Some(Why::User);
    let vacant = Holder::Vacant {
        was: "@a/one".into(),
    };
    assert_eq!(roster.holder("todos/v1", false), vacant);
    assert_eq!(
        roster.holder("todos/v1", true),
        Holder::Plugin("@a/two".into())
    );
    roster.plugins.remove("@a/one");
    roster.leave("@a/one", &|_| false);
    assert_eq!(roster.holder("todos/v1", false), vacant);
    assert!(roster.choose("todos/v1", "@a/two"));
    assert_eq!(roster.holders("todos/v1"), ["@a/two"]);
    roster.plugins.remove("@a/two");
    roster.leave("@a/two", &|_| false);
    assert_eq!(roster.holder("todos/v1", false), Holder::Nobody);
}

#[test]
fn a_damaged_file_is_set_aside_and_the_last_good_one_is_used() {
    let (home, roster) = with(&["@a/one"]);
    let path = home.path().join("roster.json");
    roster.save().unwrap();
    fs::write(&path, b"{\"plugins\": {").unwrap();
    let (again, loaded) = Roster::load(path.clone());
    let Loaded::Remembered { broken } = loaded else {
        panic!("{loaded:?}")
    };
    assert_eq!(fs::read(broken).unwrap(), b"{\"plugins\": {");
    assert_eq!(
        again.holder("todos/v1", false),
        Holder::Plugin("@a/one".into())
    );
    fs::remove_file(&path).unwrap();
    assert!(Roster::load(path).0.on("@a/one"));
}

#[test]
fn an_entry_nobody_understands_is_skipped_and_kept_in_the_file() {
    let (home, roster) = with(&["@a/one"]);
    let path = home.path().join("roster.json");
    roster.save().unwrap();
    let mut all: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    all["plugins"]["@a/odd"] = serde_json::json!({ "version": 5 });
    all["later"] = serde_json::json!([1]);
    fs::write(&path, all.to_string()).unwrap();
    let (mut again, loaded) = Roster::load(path.clone());
    assert_eq!(
        loaded,
        Loaded::Partly {
            skipped: vec!["@a/odd".into()]
        }
    );
    again
        .change(|roster| roster.plugins.insert("@a/two".into(), entry("2.0.0")))
        .unwrap();
    let kept: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(kept["plugins"]["@a/odd"]["version"], 5);
    assert_eq!(kept["later"][0], 1);
    let last = fs::read(crate::paper::last(&path)).unwrap();
    let last: Value = serde_json::from_slice(&last).unwrap();
    assert!(last["plugins"].get("@a/one").is_some());
    assert!(last["plugins"].get("@a/two").is_none());
}

#[test]
fn a_damaged_file_brings_back_nothing_that_was_taken_away() {
    let (home, mut roster) = with(&["@a/one"]);
    let path = home.path().join("roster.json");
    roster
        .change(|roster| roster.deputy = Some("@a/one".into()))
        .unwrap();
    let (mut roster, _) = Roster::load(path.clone());
    assert_eq!(roster.deputy.as_deref(), Some("@a/one"));
    roster.change(|roster| roster.dismiss("@a/one")).unwrap();
    fs::write(&path, b"{").unwrap();
    let (again, loaded) = Roster::load(path);
    assert!(matches!(loaded, Loaded::Remembered { .. }));
    assert_eq!(again.deputy, None);
    assert!(again.on("@a/one"));
}

#[test]
fn a_file_that_cannot_be_read_is_never_overwritten() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("roster.json");
    fs::create_dir(&path).unwrap();
    let (mut roster, loaded) = Roster::load(path);
    assert!(matches!(loaded, Loaded::Unreadable { .. }));
    assert!(
        roster
            .change(|roster| roster.plugins.insert("@a/one".into(), entry("1.0.0")))
            .is_err()
    );
    assert!(roster.plugins.is_empty());
}
