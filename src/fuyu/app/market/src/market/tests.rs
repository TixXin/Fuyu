use fuyu_api::PluginRuntime;
use semver::Version;
use serde_json::json;

use super::{
    author::{author, moved, pin},
    choose::{Host, choose},
    index::{Hosts, Index, is_address},
    revoked::{List, Revoked},
    seal::{Document, Unsealed, unseal},
    sign::{Key, Signature, Trust, sha256, signatures, signer},
};
use crate::package::signed;

const DAY: i64 = 24 * 60 * 60 * 1000;

fn seven() -> Key {
    Key { key_id: "fe812c12f3ab4ce6".into(), public_key: "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=".into() }
}

fn eight() -> Key {
    Key { key_id: "5c29b78f10a35a49".into(), public_key: "E5j2LG0aRXxRumpLXz29L2n8qTIWIY3ImX5Ba9F9k8o=".into() }
}

fn by_seven(signature: &str) -> Signature {
    Signature { key_id: seven().key_id, signature: signature.into() }
}

const TEXT: &str = "wZmkacssOoO8n9tfBmC00vtzvVILgPXwCWvzGkwtB7CTQSY2dPrULhLxxqBukNvIilstTxMeBDDc7FYf/0h/Dg==";
const COMMIT: &str = "gPofBktVu+W1nJ2b4US0xeYGQfPg/KSvu9MtS08rbhcF97LABPGw3lh4b5lQjpe1D3QLDKNYIK/GI333nZiNBg==";
const ENDORSED: &str = "8uGGocJ0T8/eML/TAV5kkktYMdAFcMhmL5Avb43Cc2iwxDFQ8Rn38u5WYQr0CXhyTiFLX+R/5n+BU4byxIE3Aw==";
const DIGEST: &str = "29818a0b935b628759d1ae51c6cea3de575440c3f5c526507246e8c4a8173336";
const PACKAGE: &str = "wqIto3Pqbfb6vUwXESR3ufjrTJ8KBt/qT94iF9+3dZFPaTNXKNC76tpkcU0rGmatzMyWa1spc9kKMuqSA2OcDQ==";

#[test]
fn what_the_old_tools_sign_is_understood() {
    let text = b"{\"a\":1}\n";
    let keys = [eight(), seven()];
    assert_eq!(signer(text, &[by_seven(TEXT)], &keys), Some(&seven()));
    assert_eq!(signer(b"{\"a\":2}\n", &[by_seven(TEXT)], &keys), None);
    assert_eq!(signer(text, &[by_seven(TEXT)], &[eight()]), None);
    let claims = Signature { key_id: eight().key_id, ..by_seven(TEXT) };
    assert_eq!(signer(text, &[claims], &keys), None);
    let lies = Key { key_id: eight().key_id, ..seven() };
    assert!(!lies.is_sound());
    for broken in ["", "AAAA", &TEXT[4..], &format!("{TEXT} ")] {
        assert_eq!(signer(text, &[by_seven(broken)], &keys), None, "{broken}");
    }
    assert_eq!(signer(text, &[], &keys), None);
    assert_eq!(signer(text, &[by_seven(TEXT)], &[]), None);
}

#[test]
fn a_signature_file_holds_one_or_many() {
    let one = json!({ "keyId": "a", "signature": "b" });
    assert_eq!(signatures(one.to_string().as_bytes()).len(), 1);
    assert_eq!(signatures(json!([one, one]).to_string().as_bytes()).len(), 2);
    for other in ["", "[]", "{}", "null", "[{\"keyId\":1}]"] {
        assert!(signatures(other.as_bytes()).is_empty(), "{other}");
    }
}

#[test]
fn one_key_never_does_both_jobs() {
    let trust = |index: &[Key], revocation: &[Key]| Trust { index: index.to_vec(), revocation: revocation.to_vec() };
    assert!(trust(&[seven()], &[eight()]).is_sound());
    assert!(!trust(&[seven()], &[seven()]).is_sound());
    assert!(!trust(&[seven(), eight()], &[eight()]).is_sound());
    assert!(!trust(&[], &[eight()]).is_sound());
    assert!(!trust(&[seven()], &[]).is_sound());
    assert!(super::Place::default().trust.is_sound());
}

#[test]
fn a_package_the_market_signed_is_known_and_nothing_else_is() {
    let files = [("plugin.toml", "x"), ("assets/\u{1f600}.md", "y"), ("assets/\u{ff01}.md", "z")];
    let sums = files.map(|(name, content)| (name.to_owned(), sha256(content.as_bytes())));
    assert_eq!(signed::digest(&sums), DIGEST);
    let with_itself = [&sums[..], &[(signed::FILE.to_owned(), sha256(b"any"))]].concat();
    assert_eq!(signed::digest(&with_itself), DIGEST);
    let file = |role: &str, version: &str, digest: &str| {
        let by = json!({ "role": role, "keyId": seven().key_id, "signature": PACKAGE });
        json!({ "format": 1, "name": "@fuyu/b", "version": version, "digest": digest, "signatures": [by] }).to_string()
    };
    let check = |file: String, digest: &str| signed::by_the_market(file.as_bytes(), digest, &[seven()]);
    let known = check(file("market", "1.0.0", DIGEST), DIGEST).unwrap();
    assert_eq!((known.id.as_str(), known.version.as_str()), ("@fuyu/b", "1.0.0"));
    let other = "0".repeat(64);
    assert_eq!(check(file("market", "1.0.0", DIGEST), &other), None);
    assert_eq!(check(file("market", "1.0.0", &other), &other), None);
    assert_eq!(check(file("market", "1.0.1", DIGEST), DIGEST), None);
    assert_eq!(check(file("author", "1.0.0", DIGEST), DIGEST), None);
}

fn version(version: &str, more: serde_json::Value) -> serde_json::Value {
    let mut all = json!({
        "version": version,
        "repository": "https://github.com/a/b",
        "commit": "0".repeat(40),
        "url": "https://example.com/b.fuyu",
        "sha256": "1".repeat(64),
        "size": 10,
        "publishedAt": "2026-12-01T00:00:00Z",
        "title": { "zh": "乙", "en": "B" },
        "summary": { "zh": "乙", "en": "B" },
        "icon": "puzzle",
    });
    let more = more.as_object().unwrap().clone();
    all.as_object_mut().unwrap().extend(more);
    all
}

fn index(plugins: &serde_json::Value) -> Index {
    let text = json!({
        "format": 4, "serial": 5, "generatedAt": "2026-12-20T00:00:00Z", "expires": "2026-12-30T00:00:00Z",
        "revokedSerial": 1, "plugins": plugins,
    });
    Index::read(text.to_string().as_bytes(), Hosts::Any).unwrap()
}

fn official(versions: &[serde_json::Value]) -> serde_json::Value {
    let repository = json!({ "repository": "https://github.com/TixXin/fuyu" });
    let versions = versions.iter().cloned().map(|mut version| {
        version.as_object_mut().unwrap().extend(repository.as_object().unwrap().clone());
        version
    });
    json!({ "id": "@fuyu/b", "publisher": { "github": "TixXin", "official": true }, "versions": versions.collect::<Vec<_>>() })
}

#[test]
fn an_author_who_signed_is_known_by_the_key_and_a_new_key_needs_the_old_one() {
    let signed = json!({ "authorSignature": { "keyId": seven().key_id, "signature": COMMIT } });
    let endorsed = json!({ "keyId": eight().key_id, "publicKey": eight().public_key,
        "endorsedBy": { "keyId": seven().key_id, "signature": ENDORSED } });
    let listing = |keys: serde_json::Value, version: serde_json::Value| {
        let one = json!({ "id": "@a/b", "publisher": { "github": "a", "official": false }, "authorKeys": keys, "versions": [version] });
        index(&json!([one]))
    };
    let read = listing(json!([seven(), endorsed]), version("1.0.0", signed.clone()));
    let one = read.get("@a/b").unwrap();
    let release = &one.releases[0];
    assert_eq!(author(one, release).unwrap().key, seven());
    assert_eq!(release.runtime, PluginRuntime::Rust);
    for runtime in ["node", "rust"] {
        let mut changed = version("1.0.0", signed.clone());
        changed["runtime"] = runtime.into();
        let changed = listing(json!([seven()]), changed);
        assert!(changed.get("@a/b").unwrap().releases.is_empty());
    }
    let pinned = pin(one, release, None);
    assert_eq!(moved(one, release, Some(&pinned)), None);
    let mut elsewhere = pinned.clone();
    elsewhere.repository = "https://github.com/a/c".into();
    assert_eq!(moved(one, release, Some(&elsewhere)), Some(super::Moved::Repository));
    let mut stranger = pinned;
    stranger.keys = [eight().key_id].into();
    assert_eq!(moved(one, release, Some(&stranger)), Some(super::Moved::Signer));

    for (keys, version) in [
        (json!([seven()]), version("1.0.1", signed.clone())),
        (json!([eight()]), version("1.0.0", signed.clone())),
        (json!([seven()]), version("1.0.0", json!({}))),
        (json!([]), version("1.0.0", signed)),
    ] {
        let read = listing(keys, version);
        assert!(read.listings.iter().all(|listing| listing.releases.is_empty()));
        assert_eq!(read.unread.len(), 1, "{:?}", read.unread);
    }
}

#[test]
fn something_wrong_in_one_plugin_leaves_the_others() {
    let good = || version("1.0.0", json!({}));
    let bad = [
        json!({ "url": "http://example.com/b.fuyu" }),
        json!({ "url": "https://a@example.com/b.fuyu" }),
        json!({ "url": "https:///b.fuyu" }),
        json!({ "url": "http://127.0.0.1:80/b.fuyu" }),
        json!({ "sha256": "A".repeat(64) }),
        json!({ "size": 0 }),
        json!({ "size": 21 << 20 }),
        json!({ "version": "1.0" }),
        json!({ "version": "../1.0.0" }),
        json!({ "commit": "main" }),
        json!({ "title": "B" }),
        json!({ "publishedAt": "yesterday" }),
        json!({ "icon": format!("<svg>{}", " ".repeat(20_000)) }),
    ];
    for more in bad {
        let read = index(&json!([official(&[version("2.0.0", more.clone()), good()])]));
        let releases = &read.get("@fuyu/b").unwrap().releases;
        assert_eq!(releases.len(), 1, "{more}");
        assert_eq!(read.unread.len(), 1, "{more}");
    }
    let mut pretends = official(&[good()]);
    pretends["publisher"]["official"] = false.into();
    let mut stranger = official(&[good()]);
    stranger["id"] = "@a/b".into();
    let mut path = official(&[good()]);
    path["id"] = "@fuyu/../b".into();
    let twice = official(&[good(), good()]);
    let read = index(&json!([pretends, stranger, path, 3, twice.clone(), twice]));
    assert_eq!(read.listings.len(), 1);
    assert_eq!(read.listings[0].releases.len(), 1);
    assert_eq!(read.unread.len(), 7, "{:?}", read.unread);
    let mut elsewhere = official(&[good()]);
    elsewhere["versions"][0]["repository"] = "https://github.com/TixXin/other".into();
    assert!(index(&json!([elsewhere])).listings[0].releases.is_empty());
}

#[test]
fn an_address_is_https_unless_it_is_for_trying() {
    assert!(is_address("https://example.com/a", Hosts::Any));
    assert!(is_address("http://127.0.0.1:8080/a", Hosts::AlsoThisMachine));
    for bad in ["http://example.com/a", "http://127.0.0.1.example.com/a", "file:///a", "https://a b/", "https://e.com/\n", ""] {
        assert!(!is_address(bad, Hosts::AlsoThisMachine), "{bad}");
    }
}

fn picked(versions: &[serde_json::Value], revoked: &Revoked, installed: Option<&str>, beta: bool, day: i64) -> [Option<String>; 3] {
    picked_for(versions, revoked, installed, PluginRuntime::Rust, beta, day)
}

fn picked_for(versions: &[serde_json::Value], revoked: &Revoked, installed: Option<&str>, runtime: PluginRuntime, beta: bool, day: i64) -> [Option<String>; 3] {
    let read = index(&json!([official(versions)]));
    assert_eq!(read.unread, Vec::<String>::new());
    let one = read.get("@fuyu/b").unwrap();
    let host = Host { version: &Version::new(1, 2, 0), system: "windows", offers: &|name| name == "net/v1" };
    let installed = installed.map(|version| (Version::parse(version).unwrap(), runtime));
    let start = "2026-12-01T00:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond();
    let choice = choose(one, &host, revoked, installed, beta, start + day * DAY);
    [choice.install, choice.update, choice.by_itself].map(|one| one.map(|one| one.version_text().to_owned()))
}

fn some(version: &str) -> Option<String> {
    Some(version.to_owned())
}

#[test]
fn runtimes_are_checked_per_version_and_never_switched_automatically() {
    let versions = [
        version("1.0.0", json!({})),
        version("2.0.0", json!({ "runtime": "node", "urgent": true })),
        version("3.0.0", json!({ "runtime": "ruby" })),
        version("4.0.0", json!({ "runtime": null })),
    ];
    let read = index(&json!([official(&versions)]));
    let releases = &read.get("@fuyu/b").unwrap().releases;
    assert_eq!(releases.len(), 2);
    assert_eq!(releases[0].runtime, PluginRuntime::Node);
    assert_eq!(releases[1].runtime, PluginRuntime::Rust);
    assert_eq!(read.unread.len(), 2);
    assert!(read.unread.iter().all(|why| why.contains("runtime")));
    let picked = picked(&versions[..2], &Revoked::default(), Some("1.0.0"), false, 30);
    assert_eq!(picked, [None, some("2.0.0"), None]);
    let node = |items: &[serde_json::Value]| {
        picked_for(items, &Revoked::default(), Some("1.0.0"), PluginRuntime::Node, false, 30)
    };
    assert_eq!(node(&versions[1..2]), [None, some("2.0.0"), some("2.0.0")]);
    assert_eq!(node(&[version("2.0.0", json!({}))]), [None, some("2.0.0"), None]);
}

#[test]
fn an_update_waits_three_days_unless_it_hurries() {
    let none = Revoked::default();
    let two = |more| [version("1.0.0", json!({})), version("1.1.0", more)];
    let plain = two(json!({}));
    assert_eq!(picked(&plain, &none, Some("1.0.0"), false, 2), [None, some("1.1.0"), None]);
    assert_eq!(picked(&plain, &none, Some("1.0.0"), false, 3), [None, some("1.1.0"), some("1.1.0")]);
    assert_eq!(picked(&plain, &none, None, false, 0), [some("1.1.0"), None, None]);
    let hurries = two(json!({ "urgent": true }));
    assert_eq!(picked(&hurries, &none, Some("1.0.0"), false, 0)[2], some("1.1.0"));
    let changes = two(json!({ "urgent": true, "changesData": true }));
    assert_eq!(picked(&changes, &none, Some("1.0.0"), false, 0)[2], None);
}

#[test]
fn nothing_older_or_equal_is_ever_offered() {
    let none = Revoked::default();
    let all = [version("1.0.0", json!({})), version("1.10.0", json!({})), version("1.9.0+one", json!({}))];
    for (installed, offered) in [("1.9.0", some("1.10.0")), ("1.10.0", None), ("1.10.0+two", None), ("2.0.0", None), ("1.10.0-beta.1", some("1.10.0"))] {
        let found = picked(&all, &none, Some(installed), true, 30);
        assert_eq!(found, [None, offered.clone(), offered], "{installed}");
    }
}

#[test]
fn older_is_told_from_equal_and_newer() {
    assert!(super::is_older("1.9.0", "1.10.0") && super::is_older("1.0.0-beta.1", "1.0.0"));
    assert!(!super::is_older("1.0.0+a", "1.0.0+b") && !super::is_older("2.0.0", "1.0.0") && !super::is_older("x", "1.0.0"));
}

#[test]
fn only_what_runs_here_is_offered() {
    let none = Revoked::default();
    for more in [
        json!({ "systems": ["macos"] }),
        json!({ "minFuyu": "1.2.1" }),
        json!({ "needs": ["net/v1", "net/v9"] }),
    ] {
        let all = [version("1.0.0", json!({ "needs": ["net/v1"], "minFuyu": "1.2.0", "systems": ["windows"] })), version("2.0.0", more)];
        assert_eq!(picked(&all, &none, None, false, 9)[0], some("1.0.0"));
        assert_eq!(picked(&all, &none, Some("1.0.0"), false, 9), [None, None, None]);
    }
}

#[test]
fn a_beta_comes_only_to_who_asked_and_does_not_wait() {
    let none = Revoked::default();
    let all = [version("1.0.0", json!({})), version("1.1.0-beta.1", json!({}))];
    assert_eq!(picked(&all, &none, Some("1.0.0"), false, 9), [None, None, None]);
    assert_eq!(picked(&all, &none, Some("1.0.0"), true, 0), [None, some("1.1.0-beta.1"), some("1.1.0-beta.1")]);
}

fn list(serial: u64, entries: &serde_json::Value, withdrawn: &serde_json::Value) -> List {
    let text = json!({
        "format": 4, "serial": serial, "generatedAt": "2026-12-20T00:00:00Z", "expires": "2027-12-30T00:00:00Z",
        "entries": entries, "withdrawn": withdrawn, "othersNeed": "1.3.0",
    });
    List::read(text.to_string().as_bytes(), Hosts::Any).unwrap()
}

#[test]
fn what_was_revoked_stays_revoked_until_it_is_taken_back_by_name() {
    let entry = |id: &str, version: &str, level: &str| json!({ "id": id, "name": "@fuyu/b", "version": version, "level": level, "reason": { "zh": "坏", "en": "bad" } });
    let mut revoked = Revoked::default();
    revoked.add(list(1, &json!([entry("one", "2.0.0", "disable"), entry("two", "1.5.0", "warn")]), &json!([])));
    let all = ["1.0.0", "1.5.0", "2.0.0"].map(|text| version(text, json!({})));
    assert_eq!(picked(&all, &revoked, None, false, 9)[0], some("1.0.0"));
    assert_eq!(picked(&all, &revoked, Some("1.0.0"), false, 9), [None, None, None]);
    assert!(revoked.stops("@fuyu/b", "2.0.0").is_some());
    assert!(revoked.stops("@fuyu/b", "1.5.0").is_none() && revoked.of("@fuyu/b", "1.5.0").is_some());
    revoked.add(list(2, &json!([]), &json!([])));
    assert!(revoked.stops("@fuyu/b", "2.0.0").is_some());
    revoked.add(list(3, &json!([]), &json!([{ "id": "one", "reason": { "zh": "好了", "en": "fine" } }])));
    assert!(revoked.stops("@fuyu/b", "2.0.0").is_none());
    revoked.add(list(4, &json!([entry("all", "*", "disable")]), &json!([])));
    assert!(revoked.stops("@fuyu/b", "9.9.9").is_some());
    assert!(revoked.others_need_more_than(&Version::new(1, 2, 9)) && !revoked.others_need_more_than(&Version::new(1, 3, 0)));
    let kept: Revoked = serde_json::from_str(&serde_json::to_string(&revoked).unwrap()).unwrap();
    assert_eq!(kept, revoked);
}

#[test]
fn a_revocation_that_is_not_understood_is_taken_at_its_strictest() {
    let day = "2026-12-21T00:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond();
    let reason = json!({ "zh": "坏", "en": "bad" });
    for (odd, stopped, spared) in [
        (json!({ "id": "a", "name": "@fuyu/b", "version": "1.0.0", "level": "explode", "reason": reason }), "1.0.0", Some("1.0.1")),
        (json!({ "id": "a", "name": "@fuyu/b", "version": "1.0.0", "level": "warn", "reason": 7 }), "1.0.0", Some("1.0.1")),
        (json!({ "id": "a", "name": "@fuyu/b", "version": "<2.0.0", "level": "warn", "reason": reason }), "3.0.0", None),
        (json!({ "name": "@fuyu/b" }), "3.0.0", None),
    ] {
        let mut revoked = Revoked::default();
        revoked.add(list(1, &json!([odd]), &json!([])));
        assert!(revoked.stops("@fuyu/b", stopped).is_some_and(|entry| !entry.reason.zh.is_empty()), "{odd}");
        assert!(spared.is_none_or(|version| revoked.stops("@fuyu/b", version).is_none()), "{odd}");
        assert!(revoked.stops("@fuyu/c", stopped).is_none() && revoked.is_fresh(day), "{odd}");
    }
    let mut revoked = Revoked::default();
    revoked.add(list(1, &json!([{ "id": "a", "name": "@fuyu/b", "version": "<2.0.0", "level": "warn", "reason": reason }]), &json!([])));
    revoked.add(list(2, &json!([{ "id": "a", "name": "@fuyu/b", "version": "1.0.0", "level": "warn", "reason": reason }]), &json!([])));
    assert!(revoked.stops("@fuyu/b", "1.0.0").is_none() && revoked.of("@fuyu/b", "1.0.0").is_some());
    revoked.add(list(3, &json!([7]), &json!([])));
    assert!(!revoked.is_fresh(day), "nothing is installed while a revocation does not say what it is about");
    revoked.add(list(4, &json!([]), &json!([7, { "id": "a" }])));
    assert!(revoked.is_fresh(day) && revoked.of("@fuyu/b", "1.0.0").is_none());
}

#[test]
fn an_existing_revocation_can_escalate_from_warn_to_disable() {
    let entry = |level: &str| json!({ "id": "one", "name": "@fuyu/b", "version": "1.0.0", "level": level, "reason": { "zh": "坏", "en": "bad" } });
    let mut revoked = Revoked::default();
    revoked.add(list(1, &json!([entry("warn")]), &json!([])));
    assert!(revoked.stops("@fuyu/b", "1.0.0").is_none() && revoked.of("@fuyu/b", "1.0.0").is_some());
    revoked.add(list(2, &json!([entry("disable")]), &json!([])));
    assert!(revoked.stops("@fuyu/b", "1.0.0").is_some());
}

#[test]
fn nothing_is_read_before_its_signature() {
    let unread = unseal::<Index>(b"not json", TEXT.as_bytes(), &[seven()], 0, Hosts::Any);
    assert_eq!(unread.unwrap_err(), Unsealed::NotSigned);
    let signature = json!({ "keyId": seven().key_id, "signature": TEXT }).to_string();
    let unread = unseal::<Index>(b"{\"a\":1}\r\n", signature.as_bytes(), &[seven()], 0, Hosts::Any);
    assert!(matches!(unread, Err(Unsealed::Unread(_))), "{unread:?}");
}

#[test]
fn a_plugin_alone_on_the_list_is_offered_without_those_it_only_could_use() {
    let listed: serde_json::Value = serde_json::from_str(include_str!("../../../packaging/offers.json")).unwrap();
    let ours: Vec<&str> = listed["everywhere"].as_array().unwrap().iter().filter_map(serde_json::Value::as_str).collect();
    let uses = ["clipboard/v1", "fs/v1", "island/v1", "legacy/v1", "net/v1", "search.source/v1", "timer/v1"];
    let needs: Vec<&str> = uses.into_iter().filter(|name| ours.contains(name)).collect();
    let offered = |needs: &[&str]| {
        let read = index(&json!([official(&[version("1.0.0", json!({ "needs": needs }))])]));
        let host = Host { version: &Version::new(1, 2, 0), system: "windows", offers: &|name| ours.contains(&name) };
        choose(read.get("@fuyu/b").unwrap(), &host, &Revoked::default(), None, false, 0).install.is_some()
    };
    assert!(offered(&needs));
    assert!(!offered(&uses));
}

#[test]
fn release_notes_accept_single_language_objects_and_reject_invalid_types() {
    let versions = [
        version("1.0.0", json!({ "notes": { "zh": "修好抖动" } })),
        version("1.1.0", json!({ "notes": { "en": "Fix jitter" } })),
        version("1.2.0", json!({ "notes": null })),
        version("1.3.0", json!({ "notes": {} })),
        version("1.4.0", json!({ "notes": { "zh": "仅中文", "en": null } })),
        version("1.5.0", json!({ "notes": 42 })),
        version("1.6.0", json!({ "notes": { "zh": 42 } })),
    ];
    let read = index(&json!([official(&versions)]));
    let releases = &read.get("@fuyu/b").unwrap().releases;
    assert_eq!(releases.len(), 5);
    assert_eq!(read.unread.len(), 2);
    let note_of = |ver: &str| {
        let release = releases.iter().find(|release| release.version_text() == ver).unwrap();
        (release.notes.zh.as_str(), release.notes.en.as_str())
    };
    assert_eq!(note_of("1.0.0"), ("修好抖动", ""));
    assert_eq!(note_of("1.1.0"), ("", "Fix jitter"));
    assert_eq!(note_of("1.2.0"), ("", ""));
    assert_eq!(note_of("1.3.0"), ("", ""));
    assert_eq!(note_of("1.4.0"), ("仅中文", ""));
}
