use std::{
    fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use app_system_base::{
    Code, Error, Result,
    contract::Caller,
    oneshot,
    test_dir::TestDir,
    trace::{Trace, What},
};
use fuyu_system_machine::secrets::{Get, List, MAX_NAMES, Remove, Secrets as Contract, Set};

use super::*;

const MAIL: &str = "@test/mail";
const SPY: &str = "someone.else";
const SERVICE: &str = "com.tixxin.fuyu.plugin.@test/mail";
const NEVER: usize = usize::MAX;
const SMALL: usize = 100;

struct Flaky {
    held: MemoryVault,
    writes_left: AtomicUsize,
    broken_read: Mutex<Option<Code>>,
    stuck: Mutex<Option<String>>,
}

impl Flaky {
    fn new(room: usize, lists: bool) -> Arc<Self> {
        Arc::new(Self {
            held: MemoryVault::new(room, lists),
            writes_left: AtomicUsize::new(NEVER),
            broken_read: Mutex::new(None),
            stuck: Mutex::new(None),
        })
    }

    fn accounts_held(&self) -> Vec<String> {
        self.held
            .entries()
            .into_iter()
            .map(|(_, account)| account)
            .collect()
    }

    fn put(&self, account: &str, value: &str) {
        self.held.write(SERVICE, account, value).unwrap();
    }
}

impl Vault for Flaky {
    fn room(&self) -> usize {
        self.held.room()
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        match *self.broken_read.lock().unwrap() {
            Some(code) => Err(Error::new(code, "locked")),
            None => self.held.read(service, account),
        }
    }

    fn write(&self, service: &str, account: &str, value: &str) -> Result<()> {
        let left = self.writes_left.load(Ordering::SeqCst);
        if left == 0 {
            return Err(Error::failed("the store is full"));
        }
        if left != NEVER {
            self.writes_left.store(left - 1, Ordering::SeqCst);
        }
        self.held.write(service, account, value)
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        if self.stuck.lock().unwrap().as_deref() == Some(account) {
            return Err(Error::failed("the entry is stuck"));
        }
        self.held.delete(service, account)
    }

    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>> {
        self.held.accounts(service)
    }
}

struct Bench {
    folder: TestDir,
    vault: Arc<Flaky>,
    secrets: Secrets,
    seen: Arc<Mutex<Vec<Trace>>>,
}

fn bench_with(room: usize, lists: bool) -> Bench {
    let folder = TestDir::new("secrets");
    let vault = Flaky::new(room, lists);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&seen);
    let trace: Tracer = Arc::new(move |trace| heard.lock().unwrap().push(trace));
    let secrets = Secrets::new(vault.clone(), folder.path(), RELEASE_SPACE, trace);
    Bench {
        folder,
        vault,
        secrets,
        seen,
    }
}

fn bench() -> Bench {
    bench_with(2560, true)
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> Code {
    result.expect_err("should fail").code
}

fn long(letter: char) -> String {
    letter.to_string().repeat(250)
}

fn index(bench: &Bench) -> String {
    fs::read_to_string(bench.folder.join("plugin-secrets.json")).unwrap_or_default()
}

#[test]
fn a_plugin_keeps_reads_lists_and_forgets_only_its_own() {
    for lists in [true, false] {
        let bench = bench_with(2560, lists);
        let secrets = &bench.secrets;
        secrets.set(MAIL, "token", "hunter2").unwrap();
        secrets.set(MAIL, "api", "first").unwrap();
        secrets.set(MAIL, "api", "second").unwrap();
        assert_eq!(secrets.get(MAIL, None, "api").unwrap(), "second");
        assert_eq!(secrets.list(MAIL, None).unwrap(), ["api", "token"]);
        assert_eq!(secrets.list(SPY, None).unwrap(), Vec::<String>::new());
        assert_eq!(code(secrets.get(SPY, None, "token")), Code::NotFound);
        assert!(index(&bench).contains("token"));
        assert!(!index(&bench).contains("hunter2"));
        secrets.remove(MAIL, "api").unwrap();
        secrets.remove(MAIL, "api").unwrap();
        assert_eq!(secrets.list(MAIL, None).unwrap(), ["token"]);
        assert_eq!(code(secrets.get(MAIL, None, "api")), Code::NotFound);
        assert!(bench.seen.lock().unwrap().is_empty());
    }
}

#[test]
fn another_plugin_is_reached_by_its_full_id_and_noted_without_the_value() {
    let bench = bench();
    let secrets = &bench.secrets;
    secrets.set(MAIL, "token", "hunter2").unwrap();
    assert_eq!(secrets.get(MAIL, Some(MAIL), "token").unwrap(), "hunter2");
    assert_eq!(
        code(secrets.get(SPY, Some(MAIL), "nothing")),
        Code::NotFound
    );
    assert_eq!(
        secrets.list(SPY, Some("@test/empty")).unwrap(),
        Vec::<String>::new()
    );
    assert!(bench.seen.lock().unwrap().is_empty());
    assert_eq!(secrets.get(SPY, Some(MAIL), "token").unwrap(), "hunter2");
    assert_eq!(secrets.list(SPY, Some(MAIL)).unwrap(), ["token"]);
    let note = |detail: &str| Trace {
        plugin: SPY.into(),
        what: What::OtherSecret,
        detail: detail.into(),
    };
    assert_eq!(
        *bench.seen.lock().unwrap(),
        [note("@test/mail/token"), note("@test/mail")]
    );
}

#[test]
fn host_rooms_and_uppercase_plugin_ids_are_not_reachable_by_other_plugins() {
    let bench = bench();
    let secrets = &bench.secrets;
    secrets.set("fuyu", "proxy", "host-secret").unwrap();
    secrets.set(MAIL, "token", "hunter2").unwrap();
    assert_eq!(secrets.get("fuyu", None, "proxy").unwrap(), "host-secret");
    for target in ["fuyu", "fuyu/phones/allowed", "@TEST/MAIL", "@test/Mail", "@test/mail/keys"] {
        assert_eq!(code(secrets.get(SPY, Some(target), "proxy")), Code::Protected, "{target}");
        assert_eq!(code(secrets.get(SPY, Some(target), "token")), Code::Protected, "{target}");
        assert_eq!(code(secrets.list(SPY, Some(target))), Code::Protected, "{target}");
    }
    assert!(bench.seen.lock().unwrap().is_empty());
}

#[test]
fn a_secret_that_cannot_be_read_is_never_taken_for_missing() {
    let bench = bench();
    let secrets = &bench.secrets;
    secrets.set(MAIL, "token", "hunter2").unwrap();
    for broken in [Code::Failed, Code::NotFound, Code::OsPermission] {
        *bench.vault.broken_read.lock().unwrap() = Some(broken);
        for name in ["token", "other"] {
            assert_ne!(code(secrets.get(MAIL, None, name)), Code::NotFound);
        }
        assert_ne!(code(secrets.set(MAIL, "token", "new")), Code::NotFound);
        assert_ne!(code(secrets.remove(MAIL, "token")), Code::NotFound);
    }
    *bench.vault.broken_read.lock().unwrap() = None;
    assert_eq!(secrets.get(MAIL, None, "token").unwrap(), "hunter2");
}

#[test]
fn a_damaged_entry_can_be_written_over() {
    let bench = bench();
    bench.secrets.set(MAIL, "token", "old").unwrap();
    *bench.vault.broken_read.lock().unwrap() = Some(Code::Damaged);
    assert_eq!(code(bench.secrets.get(MAIL, None, "token")), Code::Damaged);
    bench.secrets.set(MAIL, "token", "new").unwrap();
    *bench.vault.broken_read.lock().unwrap() = None;
    assert_eq!(bench.secrets.get(MAIL, None, "token").unwrap(), "new");
}

#[test]
fn bad_ids_names_and_values_are_refused() {
    let bench = bench();
    let secrets = &bench.secrets;
    for plugin in ["", ".hidden", "/root", "a..b", "a b", "a:b"] {
        assert_eq!(code(secrets.set(plugin, "n", "v")), Code::Invalid);
        assert_eq!(code(secrets.get(plugin, None, "n")), Code::Invalid);
        assert_eq!(code(secrets.get(MAIL, Some(plugin), "n")), Code::Invalid);
        assert_eq!(code(secrets.list(MAIL, Some(plugin))), Code::Invalid);
        assert_eq!(code(secrets.remove(plugin, "n")), Code::Invalid);
        assert_eq!(code(secrets.purge(plugin)), Code::Invalid);
    }
    let too_long_name = "n".repeat(65);
    for name in ["", "-n", "n:chunk-0", "名", too_long_name.as_str()] {
        assert_eq!(code(secrets.set(MAIL, name, "v")), Code::Invalid);
        assert_eq!(code(secrets.get(MAIL, None, name)), Code::Invalid);
        assert_eq!(code(secrets.remove(MAIL, name)), Code::Invalid);
    }
    secrets.set(MAIL, &"n".repeat(64), "v").unwrap();
    assert_eq!(code(secrets.set(MAIL, "n", "")), Code::Invalid);
    let refused = secrets.set(MAIL, "n", &"字".repeat(8193)).unwrap_err();
    assert_eq!(refused.code, Code::Invalid);
    assert!(!refused.message.contains('字'));
    assert_eq!(bench.vault.accounts_held().len(), 1);
}

#[test]
fn a_plugin_keeps_thirty_two_names_and_can_still_change_them() {
    let bench = bench();
    let secrets = &bench.secrets;
    for index in 0..MAX_NAMES {
        secrets.set(MAIL, &format!("n{index}"), "v").unwrap();
    }
    assert_eq!(code(secrets.set(MAIL, "more", "v")), Code::Busy);
    secrets.set(MAIL, "n0", "changed").unwrap();
    secrets.set(SPY, "more", "v").unwrap();
    secrets.remove(MAIL, "n1").unwrap();
    assert_eq!(code(secrets.set(MAIL, "N0", "v")), Code::Invalid);
    secrets.set(MAIL, "more", "v").unwrap();
}

#[test]
fn a_long_value_is_split_and_rewriting_leaves_nothing_behind() {
    let bench = bench_with(SMALL, true);
    let secrets = &bench.secrets;
    for letter in ['a', 'b', '😀'] {
        secrets.set(MAIL, "key", &long(letter)).unwrap();
        assert_eq!(secrets.get(MAIL, None, "key").unwrap(), long(letter));
        assert_eq!(secrets.list(MAIL, None).unwrap(), ["key"]);
    }
    assert_eq!(bench.vault.accounts_held().len(), 11);
    secrets.set(MAIL, "key", "tiny").unwrap();
    assert_eq!(bench.vault.accounts_held(), ["key"]);
    secrets.set(MAIL, "key", &long('c')).unwrap();
    secrets.remove(MAIL, "key").unwrap();
    assert!(bench.vault.accounts_held().is_empty());
}

#[test]
fn the_longest_value_fits_windows_entries() {
    let bench = bench();
    let longest = "😀".repeat(8192);
    bench.secrets.set(MAIL, "key", &longest).unwrap();
    assert_eq!(bench.secrets.get(MAIL, None, "key").unwrap(), longest);
}

#[test]
fn a_write_that_stops_half_way_keeps_the_old_value_and_no_pieces() {
    for before in [None, Some("tiny".to_owned()), Some(long('a'))] {
        for allowed in 0..6 {
            let bench = bench_with(SMALL, true);
            let secrets = &bench.secrets;
            if let Some(value) = &before {
                secrets.set(MAIL, "key", value).unwrap();
            }
            let held = bench.vault.accounts_held();
            bench.vault.writes_left.store(allowed, Ordering::SeqCst);
            let failed = secrets.set(MAIL, "key", &long('z')).unwrap_err();
            assert_eq!(failed.code, Code::Failed);
            assert!(!failed.message.contains('z'));
            assert_eq!(bench.vault.accounts_held(), held);
            assert_eq!(secrets.get(MAIL, None, "key").ok(), before);
            assert_eq!(index(&bench).contains("key"), before.is_some());
        }
    }
}

#[test]
fn a_missing_piece_is_damage_not_absence() {
    let bench = bench_with(SMALL, true);
    bench.secrets.set(MAIL, "key", &long('a')).unwrap();
    bench.vault.held.delete(SERVICE, "key:chunk-1").unwrap();
    assert_eq!(code(bench.secrets.get(MAIL, None, "key")), Code::Damaged);
    bench.secrets.set(MAIL, "key", "again").unwrap();
    assert_eq!(bench.secrets.get(MAIL, None, "key").unwrap(), "again");
}

#[test]
fn both_ways_the_old_app_wrote_are_read() {
    let bench = bench();
    bench.vault.put("plain", "old value");
    bench
        .vault
        .put("split", r#"{"__fuyu_chunked__":1,"chunks":2}"#);
    bench.vault.put("split:chunk-0", "first ");
    bench.vault.put("split:chunk-1", "second");
    let secrets = &bench.secrets;
    assert_eq!(secrets.get(MAIL, None, "plain").unwrap(), "old value");
    assert_eq!(secrets.get(MAIL, None, "split").unwrap(), "first second");
    assert_eq!(secrets.list(MAIL, None).unwrap(), ["plain", "split"]);
}

#[test]
fn a_value_that_looks_like_a_piece_list_comes_back_as_written() {
    let bench = bench();
    let lookalike = r#"{"__fuyu_chunked__":1,"chunks":2}"#;
    bench.secrets.set(MAIL, "key", lookalike).unwrap();
    assert_eq!(bench.secrets.get(MAIL, None, "key").unwrap(), lookalike);
}

#[test]
fn a_remove_that_fails_keeps_the_name_and_can_be_tried_again() {
    let bench = bench_with(SMALL, false);
    let secrets = &bench.secrets;
    secrets.set(MAIL, "key", &long('a')).unwrap();
    *bench.vault.stuck.lock().unwrap() = Some("key:chunk-2".into());
    assert_eq!(code(secrets.remove(MAIL, "key")), Code::Failed);
    assert_eq!(secrets.list(MAIL, None).unwrap(), ["key"]);
    assert_eq!(code(secrets.purge(MAIL)), Code::Failed);
    assert!(bench.vault.accounts_held().contains(&"key".to_owned()));
    *bench.vault.stuck.lock().unwrap() = None;
    secrets.remove(MAIL, "key").unwrap();
    assert!(bench.vault.accounts_held().is_empty());
    assert_eq!(secrets.list(MAIL, None).unwrap(), Vec::<String>::new());
}

#[test]
fn uninstalling_deletes_everything_of_one_plugin_and_nothing_else() {
    for lists in [true, false] {
        let bench = bench_with(SMALL, lists);
        let secrets = &bench.secrets;
        secrets.set(MAIL, "key", &long('a')).unwrap();
        secrets.set(MAIL, "token", "tiny").unwrap();
        secrets.set(SPY, "key", "keep").unwrap();
        if lists {
            bench.vault.put("lost:chunk-b-0", "rest");
        }
        secrets.purge(MAIL).unwrap();
        secrets.purge(MAIL).unwrap();
        assert_eq!(bench.vault.accounts_held(), ["key"]);
        assert_eq!(secrets.get(SPY, None, "key").unwrap(), "keep");
        assert!(!index(&bench).contains(MAIL));
    }
}

#[test]
fn uninstalling_reports_what_it_could_not_delete_and_remembers_it() {
    let bench = bench_with(2560, false);
    let secrets = &bench.secrets;
    secrets.set(MAIL, "a", "1").unwrap();
    secrets.set(MAIL, "b", "2").unwrap();
    *bench.vault.stuck.lock().unwrap() = Some("a".into());
    assert_eq!(code(secrets.purge(MAIL)), Code::Failed);
    assert_eq!(secrets.list(MAIL, None).unwrap(), ["a"]);
    assert_eq!(bench.vault.accounts_held(), ["a"]);
}

#[test]
fn a_list_of_names_that_cannot_be_read_stops_writes() {
    let bench = bench_with(2560, false);
    fs::create_dir_all(bench.folder.join("plugin-secrets.json")).unwrap();
    let secrets = &bench.secrets;
    assert_eq!(code(secrets.set(MAIL, "key", "v")), Code::Failed);
    assert_eq!(code(secrets.list(MAIL, None)), Code::Failed);
    assert_eq!(code(secrets.purge(MAIL)), Code::Failed);
    assert!(bench.vault.accounts_held().is_empty());
}

#[test]
fn a_damaged_list_of_names_does_not_hide_secrets_the_store_can_list() {
    let bench = bench();
    let secrets = &bench.secrets;
    secrets.set(MAIL, "key", "v").unwrap();
    fs::write(bench.folder.join("plugin-secrets.json"), "{half").unwrap();
    fs::remove_file(bench.folder.join("plugin-secrets.json.bak")).ok();
    assert_eq!(secrets.list(MAIL, None).unwrap(), ["key"]);
    secrets.purge(MAIL).unwrap();
    assert!(bench.vault.accounts_held().is_empty());
    secrets.set(MAIL, "key", "v2").unwrap();
    assert_eq!(secrets.get(MAIL, None, "key").unwrap(), "v2");
    secrets.remove(MAIL, "key").unwrap();
    assert!(bench.vault.accounts_held().is_empty());
}

#[test]
fn a_damaged_index_without_listing_restores_from_backup_or_refuses_silent_purge() {
    let bench = bench_with(2560, false);
    let secrets = &bench.secrets;
    secrets.set(MAIL, "first", "1").unwrap();
    fs::write(bench.folder.join("plugin-secrets.json"), "{half").unwrap();
    assert_eq!(secrets.list(MAIL, None).unwrap(), ["first"]);
    secrets.purge(MAIL).unwrap();
    assert!(bench.vault.accounts_held().is_empty());

    let bench = bench_with(2560, false);
    let secrets = &bench.secrets;
    secrets.set(MAIL, "token", "secret").unwrap();
    fs::write(bench.folder.join("plugin-secrets.json"), "{half").unwrap();
    fs::remove_file(bench.folder.join("plugin-secrets.json.bak")).unwrap();
    assert_eq!(code(secrets.list(MAIL, None)), Code::Damaged);
    assert_eq!(code(secrets.purge(MAIL)), Code::Damaged);
    assert_eq!(bench.vault.accounts_held(), ["token"]);

    bench.vault.writes_left.store(0, Ordering::SeqCst);
    assert_eq!(code(secrets.set(MAIL, "new", "kept")), Code::Failed);
    assert_eq!(code(secrets.list(MAIL, None)), Code::Damaged);
    assert_eq!(code(secrets.purge(MAIL)), Code::Damaged);
    bench.vault.writes_left.store(NEVER, Ordering::SeqCst);

    secrets.set(MAIL, "new", "kept").unwrap();
    assert_eq!(secrets.get(MAIL, None, "new").unwrap(), "kept");
    assert_eq!(secrets.get(MAIL, None, "token").unwrap(), "secret");
    assert_eq!(secrets.list(MAIL, None).unwrap(), ["new", "token"]);
    secrets.purge(MAIL).unwrap();
    assert!(bench.vault.accounts_held().is_empty());
}

#[test]
fn reading_an_unindexed_secret_heals_the_index() {
    let bench = bench_with(2560, false);
    bench.vault.put("orphan", "val");
    assert!(bench.secrets.list(MAIL, None).unwrap().is_empty());
    assert_eq!(bench.secrets.get(MAIL, None, "orphan").unwrap(), "val");
    assert_eq!(bench.secrets.list(MAIL, None).unwrap(), ["orphan"]);
    bench.secrets.purge(MAIL).unwrap();
    assert!(bench.vault.accounts_held().is_empty());
}

#[test]
fn the_contract_answers_each_method_and_keeps_the_error_codes() {
    let bench = bench();
    let service = SecretsService(bench.secrets.clone());
    let mail = || Caller::of(&Arc::from(MAIL));
    let set = Set::new("key".into(), "hunter2".into());
    let get = Get::new("key".into()).with_plugin(None);
    let remove = Remove::new("key".into());
    oneshot::wait(service.set(mail(), set.clone())).unwrap();
    let read = oneshot::wait(service.get(mail(), get.clone())).unwrap();
    assert_eq!(read.value, "hunter2");
    let listed = oneshot::wait(service.list(mail(), List::default())).unwrap();
    assert_eq!(listed.names, ["key"]);
    oneshot::wait(service.remove(mail(), remove.clone())).unwrap();
    let missing = oneshot::wait(service.get(mail(), get.clone())).unwrap_err();
    assert_eq!(missing.code, "not-found");
    let nobody = Caller::default;
    let refused = [
        oneshot::wait(service.set(nobody(), set)).unwrap_err(),
        oneshot::wait(service.get(nobody(), get)).unwrap_err(),
        oneshot::wait(service.remove(nobody(), remove)).unwrap_err(),
        oneshot::wait(service.list(nobody(), List::default())).unwrap_err(),
    ];
    for failure in refused {
        assert_eq!(failure.code, "bad-params");
        assert!(!failure.message.contains("hunter2"));
    }
}

#[test]
fn what_was_carried_is_kept_apart_by_the_place_it_came_from() {
    let bench = bench();
    let secrets = &bench.secrets;
    secrets.mark_carried(MAIL, "mcp", "token").unwrap();
    assert!(secrets.was_carried(MAIL, "mcp", "token").unwrap());
    assert!(!secrets.was_carried(MAIL, "sync", "token").unwrap());
    secrets.mark_carried(MAIL, "sync", "token").unwrap();
    assert!(secrets.was_carried(MAIL, "mcp", "token").unwrap());
    assert!(secrets.was_carried(MAIL, "sync", "token").unwrap());
    assert_eq!(code(secrets.mark_carried(MAIL, "a/b", "token")), Code::Invalid);
    secrets.purge(MAIL).unwrap();
    assert!(!secrets.was_carried(MAIL, "mcp", "token").unwrap());
}
