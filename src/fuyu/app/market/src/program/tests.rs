mod server;

use std::{
    fs,
    io::{Cursor, Write},
    time::Duration,
};

use app_system_net::ProxySettings;
use server::{Reply, Server, net};
use tempfile::{TempDir, tempdir};
use tokio::time::timeout;

use super::*;
use crate::{backup::files, node::NODE};

fn executable() -> Vec<u8> {
    let mut bytes = vec![0; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60] = 72;
    bytes[72..78].copy_from_slice(b"PE\0\0\x64\x86");
    bytes
}

fn packed(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn sample(version: &str) -> (Package, Vec<u8>) {
    let name = format!("node-v{version}-win-x64");
    let mut program = executable();
    program.extend_from_slice(version.as_bytes());
    let bytes = packed(&[(&format!("{name}/node.exe"), &program), (&format!("{name}/README"), b"ignored")]);
    let package = Package {
        kind: &NODE, version: version.into(), protocol: 1, target: "win-x64", file: format!("{name}.zip"),
        size: bytes.len() as u64, sha256: files::sum_of(&bytes), program_sha256: files::sum_of(&program),
    };
    (package, bytes)
}

struct Setup {
    data: TempDir,
    usage: Arc<Mutex<Usage>>,
}

impl Setup {
    fn new() -> Self {
        Self { data: tempdir().unwrap(), usage: Arc::default() }
    }

    fn runtime(&self, pins: Vec<Package>, net: Net, sources: Vec<String>) -> Runtime {
        let usage = Arc::clone(&self.usage);
        Runtime::new(self.data.path(), net, move || usage.lock().unwrap().clone(), pins, sources).unwrap()
    }

    fn at(&self, package: &Package, server: &Server) -> Runtime {
        self.runtime(vec![package.clone()], net(None), vec![server.url()])
    }

    fn local(&self, bytes: &[u8]) -> PathBuf {
        let path = self.data.path().join("离线 Node 包.zip");
        fs::write(&path, bytes).unwrap();
        path
    }

    fn partial(&self, package: &Package, bytes: &[u8]) -> PathBuf {
        let folder = self.data.path().join("runtime");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!(".fuyu-node-{}.part", package.sha256));
        fs::write(&path, bytes).unwrap();
        path
    }
}

#[test]
fn all_four_names_come_from_exact_versions_and_the_host_platform() {
    let mut table = serde_json::from_str::<serde_json::Value>(include_str!("../node/pins.json")).unwrap();
    let version = table[0]["version"].as_str().unwrap().to_owned();
    let digest = files::sum_of(b"test");
    for pin in table.as_array_mut().unwrap() {
        for package in pin["packages"].as_array_mut().unwrap() {
            package["size"] = 17.into();
            package["sha256"] = digest.clone().into();
            package["programSha256"] = digest.clone().into();
        }
    }
    let find = |os, arch| pins::for_platform(&NODE, &table.to_string(), os, arch);
    for (os, arch, suffix) in [
        ("windows", "x86_64", "win-x64.zip"),
        ("windows", "aarch64", "win-arm64.zip"),
        ("macos", "x86_64", "darwin-x64.tar.xz"),
        ("macos", "aarch64", "darwin-arm64.tar.xz"),
    ] {
        let pins = find(os, arch).unwrap();
        assert_eq!(pins[0].file, format!("node-v{version}-{suffix}"));
        assert_eq!(pins[0].executable(), if os == "windows" { "node.exe" } else { "bin/node" });
    }
    assert_eq!(find("linux", "x86_64"), Err(Failure::Unsupported));
    assert_eq!(find("windows", "x86"), Err(Failure::Unsupported));
    let read = |table: &serde_json::Value| pins::for_platform(&NODE, &table.to_string(), "windows", "x86_64");
    let index = table[0]["packages"].as_array().unwrap().iter().position(|p| p["target"] == "win-x64").unwrap();
    for (key, value) in [("size", serde_json::json!(0)), ("sha256", "invalid".into()), ("programSha256", "".into())] {
        let mut broken = table.clone();
        broken[0]["packages"][index][key] = value;
        assert!(matches!(read(&broken), Err(Failure::Unpinned(_))));
    }
    table[0]["packages"][index]["size"] = (NODE.most + 1).into();
    assert_eq!(read(&table), Err(Failure::InvalidTable));
    table[0]["packages"][index]["size"] = 17.into();
    for version in ["latest", "../1.0.0", "0.4", "0.5.1-rc.0", "0.4.0+other"] {
        table[0]["version"] = version.into();
        assert_eq!(read(&table), Err(Failure::InvalidTable));
    }
}

#[tokio::test]
async fn interrupted_download_resumes_after_reopening_then_works_offline() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([Reply::body(&bytes[..21]), Reply::range(&bytes, 21)]);
    let runtime = setup.at(&pin, &server);
    assert_eq!(runtime.program().await, Err(Failure::Missing));
    assert!(matches!(runtime.prepare().await, Err(Failure::Network(_))));
    assert!(matches!(runtime.status(), State::Broken(Failure::Network(_))));
    let runtime = setup.at(&pin, &server);
    let ready = runtime.prepare().await.unwrap();
    assert_eq!(runtime.status(), State::Ready(ready.clone()));
    assert!(ready.path.is_absolute());
    assert_eq!(ready.path.file_name().unwrap(), "node.exe");
    assert!(!ready.path.with_file_name("README").exists());
    assert_eq!(files::look(&ready.path).unwrap().sum, pin.program_sha256);
    assert_eq!(setup.at(&pin, &server).prepare().await.unwrap(), ready);
    let asked = server.requests();
    assert_eq!(asked.len(), 2);
    assert!(asked[0].starts_with("get /v1.0.0/node-v1.0.0-win-x64.zip "));
    assert!(asked[1].contains("range: bytes=21-"));
}

#[tokio::test]
async fn mismatched_ranges_and_bad_prefixes_restart_without_appending_to_the_wrong_bytes() {
    let (pin, bytes) = sample("1.0.0");
    for response in [
        Reply::range(&bytes, 8),
        Reply::status(206).header("Content-Range: bytes 7-10/11"),
        Reply::status(206).header(&format!("Content-Range: bytes 7-10/{}", bytes.len())),
        Reply::status(206),
        Reply::status(416),
        Reply::range(&bytes, 7),
    ] {
        let setup = Setup::new();
        setup.partial(&pin, b"not zip");
        let server = Server::new([response, Reply::body(&bytes)]);
        setup.at(&pin, &server).prepare().await.unwrap();
        let asked = server.requests();
        assert_eq!(asked.len(), 2);
        assert!(asked[0].contains("range: bytes=7-"));
        assert!(!asked[1].contains("range:"));
    }
    let setup = Setup::new();
    setup.partial(&pin, &bytes[..5]);
    let server = Server::new([Reply::body(&bytes)]);
    setup.at(&pin, &server).prepare().await.unwrap();
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn invalid_http_answers_do_not_become_a_program_or_block_a_retry() {
    let (pin, bytes) = sample("1.0.0");
    let mut damaged = bytes.clone();
    damaged[0] ^= 1;
    for (response, error) in [
        (Reply::status(503), Failure::Status(503)),
        (Reply::status(302).header("Location: http://example.invalid/"), Failure::Status(302)),
        (Reply::range(&bytes, 0), Failure::Range),
        (Reply::body(&bytes).header("Content-Length: 1"), Failure::Size),
        (Reply::body(&vec![0; bytes.len() + 1]), Failure::Size),
        (Reply::body(&damaged), Failure::ArchiveHash),
    ] {
        let setup = Setup::new();
        let server = Server::new([response, Reply::body(&bytes)]);
        let runtime = setup.at(&pin, &server);
        assert_eq!(runtime.prepare().await, Err(error.clone()));
        assert_eq!(runtime.status(), State::Broken(error));
        assert_eq!(runtime.program().await, Err(Failure::Missing));
        runtime.prepare().await.unwrap();
        assert_eq!(server.requests().len(), 2);
    }
}

#[tokio::test]
async fn mirrors_share_verified_bytes_and_a_new_request_uses_the_new_proxy() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let first = Server::new([Reply::body(&bytes[..17])]);
    let second = Server::new([Reply::range(&bytes, 17)]);
    let runtime = setup.runtime(vec![pin.clone()], net(None), vec![first.url(), second.url()]);
    runtime.prepare().await.unwrap();
    assert_eq!(first.requests().len(), 1);
    assert!(second.requests()[0].contains("range: bytes=17-"));

    let setup = Setup::new();
    let down = Server::new([Reply::status(502)]);
    let working = Server::new([Reply::body(&bytes)]);
    let network = net(Some(down.url()));
    let runtime = setup.runtime(vec![pin], network.clone(), vec!["http://node.test".into()]);
    assert_eq!(runtime.prepare().await, Err(Failure::Status(502)));
    assert_eq!(down.requests().len(), 1);
    network.set_proxy(ProxySettings::Manual { url: working.url(), bypass: String::new() });
    runtime.prepare().await.unwrap();
    assert!(working.requests()[0].starts_with("get http://node.test/"));
}

async fn received(state: &mut watch::Receiver<State>) -> Progress {
    timeout(Duration::from_secs(5), async {
        loop {
            state.changed().await.unwrap();
            if let State::Downloading(progress) = &*state.borrow_and_update()
                && matches!(progress.phase, Phase::Download(_)) && progress.have == 9
            {
                return progress.clone();
            }
        }
    }).await.unwrap()
}

#[tokio::test]
async fn one_caller_cancelling_does_not_interrupt_the_other_install() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let (response, send) = Reply::paused(&bytes);
    let server = Server::new([response]);
    let runtime = setup.at(&pin, &server);
    let mut state = runtime.subscribe();
    let mut first = Box::pin(runtime.prepare());
    let mut second = Box::pin(runtime.prepare());
    assert!(futures::poll!(&mut first).is_pending());
    assert!(futures::poll!(&mut second).is_pending());
    let progress = received(&mut state).await;
    assert_eq!((progress.have, progress.all), (9, bytes.len() as u64));
    drop(first);
    assert_eq!(runtime.remove().await, Err(Failure::Busy));
    assert_eq!(runtime.import(&setup.local(&bytes)).await, Err(Failure::Busy));
    send.send(()).unwrap();
    let ready = second.await.unwrap();
    assert_eq!(runtime.program().await.unwrap(), ready);
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn last_cancellation_stops_a_stalled_request_and_keeps_the_partial_archive() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let (response, resume) = Reply::paused(&bytes);
    let server = Server::new([response, Reply::range(&bytes, 9)]);
    let runtime = setup.at(&pin, &server);
    let mut state = runtime.subscribe();
    let mut install = Box::pin(runtime.prepare());
    assert!(futures::poll!(&mut install).is_pending());
    received(&mut state).await;
    drop(install);
    timeout(Duration::from_secs(5), async {
        while !matches!(*state.borrow_and_update(), State::Missing) {
            state.changed().await.unwrap();
        }
    }).await.unwrap();
    drop(resume);
    setup.at(&pin, &server).prepare().await.unwrap();
    assert!(server.requests()[1].contains("range: bytes=9-"));
}

#[tokio::test]
async fn two_managers_share_one_download_and_a_failed_job_is_retryable_by_both() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([Reply::status(500), Reply::body(&bytes)]);
    let a = setup.at(&pin, &server);
    let b = setup.at(&pin, &server);
    let (one, two) = tokio::join!(a.prepare(), a.prepare());
    assert_eq!(one, Err(Failure::Status(500)));
    assert_eq!(two, one);
    let (one, two) = tokio::join!(a.prepare(), b.prepare());
    assert_eq!(one.unwrap(), two.unwrap());
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn an_interrupted_publish_reuses_the_complete_part_and_then_the_installed_file() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([]);
    let part = setup.partial(&pin, &bytes);
    let home = part.parent().unwrap();
    let stage = home.join(".fuyu-node-stage");
    fs::create_dir(&stage).unwrap();
    fs::write(stage.join("node.exe"), b"cut").unwrap();
    let runtime = setup.at(&pin, &server);
    let ready = runtime.prepare().await.unwrap();
    assert!(!part.exists() && !stage.exists());
    fs::remove_file(home.join(".fuyu-node-active.json")).unwrap();
    assert_eq!(setup.at(&pin, &server).prepare().await.unwrap(), ready);
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn oversized_and_corrupt_complete_parts_are_discarded_before_requesting_bytes() {
    let (pin, bytes) = sample("1.0.0");
    for len in [bytes.len(), bytes.len() + 1] {
        let setup = Setup::new();
        let part = setup.partial(&pin, &vec![0; len]);
        let server = Server::new([Reply::body(&bytes)]);
        setup.at(&pin, &server).prepare().await.unwrap();
        assert!(!part.exists());
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert!(!requests[0].contains("range:"));
    }
}

#[tokio::test]
async fn offline_install_checks_the_archive_then_rechecks_the_program_before_use() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([]);
    let runtime = setup.at(&pin, &server);
    assert_eq!(runtime.import(&setup.local(b"short")).await, Err(Failure::Size));
    assert_eq!(runtime.import(&setup.local(&vec![0; bytes.len()])).await, Err(Failure::ArchiveHash));
    let local = setup.local(&bytes);
    let ready = runtime.import(&local).await.unwrap();
    assert_eq!(fs::read(&local).unwrap(), bytes);
    assert_eq!(runtime.status(), State::Ready(ready.clone()));
    let mut changed = fs::read(&ready.path).unwrap();
    changed[120] ^= 1;
    fs::write(&ready.path, changed).unwrap();
    assert_eq!(runtime.program().await, Err(Failure::Program));
    assert_eq!(runtime.status(), State::Broken(Failure::Program));
    assert_eq!(runtime.import(&local).await.unwrap(), ready);
    assert_eq!(runtime.program().await.unwrap(), ready);
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn untrusted_members_wrong_machine_and_wrong_executable_digest_never_publish() {
    let (pin, bytes) = sample("1.0.0");
    let name = pin.member();
    let mut arm = executable();
    arm[76..78].copy_from_slice(&0xaa64_u16.to_le_bytes());
    let mut link = bytes.clone();
    let central = link.windows(4).position(|window| window == b"PK\x01\x02").unwrap();
    link[central + 5] = 3;
    link[central + 40..central + 42].copy_from_slice(&0o120_777_u16.to_le_bytes());
    let mut damaged = bytes.clone();
    damaged[14] ^= 1;
    damaged[central + 16] ^= 1;
    let mut escape = packed(&[("ok/escape", b"never"), (&name, &executable())]);
    for at in 0..escape.len() - 9 {
        if &escape[at..at + 9] == b"ok/escape" {
            escape[at..at + 2].copy_from_slice(b"..");
        }
    }
    for (archive, program, why) in [
        (escape, executable(), Failure::BadPath),
        (link, executable(), Failure::Archive),
        (damaged, executable(), Failure::Archive),
        (vec![0; 64], executable(), Failure::Archive),
        (packed(&[("node-v2.0.0-win-x64/node.exe", &executable())]), executable(), Failure::Archive),
        (packed(&[(&name, &arm)]), arm, Failure::Program),
        (bytes, executable(), Failure::Program),
    ] {
        let setup = Setup::new();
        let mut pin = pin.clone();
        pin.sha256 = files::sum_of(&archive);
        pin.program_sha256 = files::sum_of(&program);
        pin.size = archive.len() as u64;
        let server = Server::new([]);
        let runtime = setup.at(&pin, &server);
        assert_eq!(runtime.import(&setup.local(&archive)).await, Err(why));
        assert!(!setup.data.path().join("runtime/escape").exists());
        assert!(!setup.data.path().join("runtime").join(pin.folder()).exists());
        assert_eq!(runtime.program().await, Err(Failure::Missing));
        assert!(server.requests().is_empty());
    }
}

#[tokio::test]
async fn a_disk_failure_or_unknown_directory_does_not_destroy_files() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([]);
    let runtime = setup.at(&pin, &server);
    let home = setup.data.path().join("runtime");
    fs::write(&home, b"data").unwrap();
    assert_eq!(runtime.prepare().await, Err(Failure::BadPath));
    assert_eq!(fs::read(&home).unwrap(), b"data");
    fs::remove_file(&home).unwrap();
    let other = home.join(pin.folder());
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("node.exe"), b"private").unwrap();
    assert_eq!(runtime.import(&setup.local(&bytes)).await, Err(Failure::BadPath));
    runtime.remove().await.unwrap();
    assert_eq!(fs::read(other.join("node.exe")).unwrap(), b"private");
    let active = home.join(".fuyu-node-active.json");
    fs::write(&active, b"bad json").unwrap();
    assert_eq!(runtime.program().await, Err(Failure::InvalidTable));
    fs::rename(&other, home.join("unmanaged")).unwrap();
    let ready = runtime.import(&setup.local(&bytes)).await.unwrap();
    assert_eq!(runtime.program().await.unwrap(), ready);
    assert_eq!(fs::read(home.join("unmanaged/node.exe")).unwrap(), b"private");
    assert!(server.requests().is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_in_the_runtime_tree_never_redirects_writes_or_removal() {
    use std::os::unix::fs::symlink;

    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([]);
    let runtime = setup.at(&pin, &server);
    let home = setup.data.path().join("runtime");
    let outside = tempdir().unwrap();
    let untouched = outside.path().join("node.exe");
    fs::write(&untouched, b"other").unwrap();
    symlink(outside.path(), &home).unwrap();
    assert_eq!(runtime.prepare().await, Err(Failure::BadPath));
    assert_eq!(runtime.remove().await, Err(Failure::BadPath));
    fs::remove_file(&home).unwrap();
    fs::create_dir(&home).unwrap();
    symlink(outside.path(), home.join(pin.folder())).unwrap();
    assert_eq!(runtime.import(&setup.local(&bytes)).await, Err(Failure::BadPath));
    assert_eq!(fs::read(&untouched).unwrap(), b"other");
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn switching_requires_a_good_handshake_and_stopped_instances_and_rollback_rechecks_revocation() {
    let setup = Setup::new();
    let (old, old_bytes) = sample("1.0.0");
    let (new, new_bytes) = sample("2.0.0");
    let server = Server::new([Reply::body(&vec![0; new_bytes.len()]), Reply::body(&new_bytes)]);
    let previous = setup.at(&old, &server).import(&setup.local(&old_bytes)).await.unwrap();
    let runtime = setup.runtime(vec![new, old], net(None), vec![server.url()]);
    assert_eq!(runtime.prefetch().await, Err(Failure::NoPlugins));
    assert!(server.requests().is_empty());
    setup.usage.lock().unwrap().installed = 1;
    assert_eq!(runtime.prefetch().await, Err(Failure::ArchiveHash));
    assert_eq!(runtime.status(), State::Ready(previous.clone()));
    assert_eq!(runtime.rollback().await, Err(Failure::NoPrevious));
    let candidate = runtime.prefetch().await.unwrap();
    assert_eq!(runtime.program().await.unwrap(), previous);
    assert_eq!(runtime.activate(&candidate, "1.0.0", 1).await, Err(Failure::Handshake));
    assert_eq!(runtime.activate(&candidate, "2.0.0", 2).await, Err(Failure::Handshake));
    setup.usage.lock().unwrap().running = true;
    assert_eq!(runtime.activate(&candidate, "2.0.0", 1).await, Err(Failure::Busy));
    assert_eq!(runtime.program().await.unwrap(), previous);
    setup.usage.lock().unwrap().running = false;
    assert_eq!(runtime.activate(&candidate, "v2.0.0", 1).await.unwrap(), candidate);
    setup.usage.lock().unwrap().revoked.push("1.0.0".into());
    assert_eq!(runtime.rollback().await, Err(Failure::Revoked("1.0.0".into())));
    assert_eq!(runtime.program().await.unwrap(), candidate);
    setup.usage.lock().unwrap().revoked.clear();
    assert_eq!(runtime.rollback().await.unwrap(), previous);
    assert_eq!(runtime.prepare().await.unwrap(), previous);
    setup.usage.lock().unwrap().revoked.push("1.0.0".into());
    assert_eq!(runtime.program().await, Err(Failure::Revoked("1.0.0".into())));
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn removal_requires_no_users_and_keeps_legacy_and_unrelated_data() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([]);
    let runtime = setup.at(&pin, &server);
    let ready = runtime.import(&setup.local(&bytes)).await.unwrap();
    let legacy = setup.data.path().join("runtime/node-v1.0.0");
    fs::create_dir(&legacy).unwrap();
    fs::write(legacy.join("node.exe"), b"legacy").unwrap();
    let data = setup.data.path().join("plugin.data");
    fs::write(&data, b"mine").unwrap();
    let part = setup.partial(&pin, b"partial");
    assert_eq!(runtime.cached_bytes().await.unwrap(), fs::metadata(&ready.path).unwrap().len() + 7);
    for usage in [
        Usage { installed: 1, ..Usage::default() },
        Usage { running: true, ..Usage::default() },
        Usage { installing: true, ..Usage::default() },
        Usage { rollback: true, ..Usage::default() },
    ] {
        *setup.usage.lock().unwrap() = usage;
        assert_eq!(runtime.remove().await, Err(Failure::Busy));
        assert!(ready.path.is_file());
    }
    *setup.usage.lock().unwrap() = Usage::default();
    runtime.remove().await.unwrap();
    assert_eq!(runtime.status(), State::Missing);
    assert_eq!(runtime.program().await, Err(Failure::Missing));
    assert!(!ready.path.exists());
    assert!(!part.exists());
    assert_eq!(runtime.cached_bytes().await.unwrap(), 0);
    assert_eq!(fs::read(legacy.join("node.exe")).unwrap(), b"legacy");
    assert_eq!(fs::read(data).unwrap(), b"mine");
}

#[tokio::test]
async fn interrupted_removal_is_only_finished_on_reopening_without_users() {
    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([]);
    let runtime = setup.at(&pin, &server);
    let ready = runtime.import(&setup.local(&bytes)).await.unwrap();
    let obstacle = setup.data.path().join("runtime/.fuyu-node-stage");
    fs::write(&obstacle, b"occupied").unwrap();
    assert_eq!(runtime.remove().await, Err(Failure::BadPath));
    fs::remove_file(obstacle).unwrap();
    setup.usage.lock().unwrap().installed = 1;
    let reopened = setup.at(&pin, &server);
    reopened.refresh().await.unwrap();
    assert_eq!(reopened.status(), State::Ready(ready.clone()));
    setup.usage.lock().unwrap().installed = 0;
    let reopened = setup.at(&pin, &server);
    reopened.refresh().await.unwrap();
    assert_eq!(reopened.status(), State::Missing);
    assert!(!ready.path.exists());
}

#[tokio::test]
async fn a_failed_background_worker_leaves_no_waiters_or_permanent_lock() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let setup = Setup::new();
    let (pin, bytes) = sample("1.0.0");
    let server = Server::new([Reply::body(&bytes)]);
    let once = AtomicBool::new(true);
    let usage = move || {
        assert!(!once.swap(false, Ordering::Relaxed), "the caller stopped");
        Usage::default()
    };
    let runtime = Runtime::new(setup.data.path(), net(None), usage, vec![pin], vec![server.url()]).unwrap();
    let (one, two) = tokio::join!(runtime.prepare(), runtime.prepare());
    assert!(matches!(one, Err(Failure::Worker(_))));
    assert_eq!(one, two);
    assert!(matches!(runtime.status(), State::Broken(Failure::Worker(_))));
    runtime.prepare().await.unwrap();
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_failure_before_the_active_file_is_replaced_keeps_the_old_selection() {
    let setup = Setup::new();
    let (old, old_bytes) = sample("1.0.0");
    let (new, new_bytes) = sample("2.0.0");
    let server = Server::new([]);
    let previous = setup.at(&old, &server).import(&setup.local(&old_bytes)).await.unwrap();
    let runtime = setup.runtime(vec![new, old], net(None), vec![server.url()]);
    let candidate = runtime.import(&setup.local(&new_bytes)).await.unwrap();
    let obstacle = setup.data.path().join("runtime/.fuyu-node-active.json.tmp");
    fs::create_dir(&obstacle).unwrap();
    assert!(matches!(runtime.activate(&candidate, "2.0.0", 1).await, Err(Failure::Disk(_))));
    assert_eq!(runtime.program().await.unwrap(), previous);
    fs::remove_dir(obstacle).unwrap();
    runtime.activate(&candidate, "2.0.0", 1).await.unwrap();
    fs::write(&previous.path, b"damaged").unwrap();
    assert_eq!(runtime.rollback().await, Err(Failure::Program));
    assert_eq!(runtime.program().await.unwrap(), candidate);
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn an_unpinned_previous_selection_recovers_on_prepare_and_offline_import() {
    let setup = Setup::new();
    let (old, old_bytes) = sample("1.0.0");
    let (new, new_bytes) = sample("2.0.0");
    let empty = Server::new([]);
    setup.at(&old, &empty).import(&setup.local(&old_bytes)).await.unwrap();
    let upgraded = setup.at(&new, &empty);
    assert_eq!(upgraded.program().await, Err(Failure::InvalidTable));
    let imported = upgraded.import(&setup.local(&new_bytes)).await.unwrap();
    assert_eq!(imported.version, "2.0.0");
    assert_eq!(upgraded.status(), State::Ready(imported.clone()));
    assert_eq!(upgraded.program().await.unwrap(), imported);

    let setup = Setup::new();
    setup.at(&old, &empty).import(&setup.local(&old_bytes)).await.unwrap();
    let server = Server::new([Reply::body(&new_bytes)]);
    let prepared = setup.at(&new, &server).prepare().await.unwrap();
    assert_eq!(prepared.version, "2.0.0");
    assert_eq!(setup.at(&new, &empty).program().await.unwrap(), prepared);
}

#[tokio::test]
async fn a_newer_version_is_taken_when_nothing_runs_and_one_that_was_given_up_is_not_taken_again() {
    let setup = Setup::new();
    let (first, first_bytes) = sample("1.0.0");
    let (second, second_bytes) = sample("2.0.0");
    let (third, third_bytes) = sample("3.0.0");
    let server = Server::new([Reply::body(&second_bytes), Reply::body(&third_bytes)]);
    setup.at(&first, &server).import(&setup.local(&first_bytes)).await.unwrap();
    setup.usage.lock().unwrap().installed = 1;
    let runtime = setup.runtime(vec![second.clone(), first.clone()], net(None), vec![server.url()]);
    assert_eq!(runtime.keep_up().await, Err(Failure::Missing));
    runtime.refresh().await.unwrap();
    setup.usage.lock().unwrap().running = true;
    assert_eq!(runtime.keep_up().await, Err(Failure::Busy));
    assert_eq!(runtime.active().unwrap().version, "1.0.0");
    setup.usage.lock().unwrap().running = false;
    runtime.keep_up().await.unwrap();
    assert_eq!(runtime.active().unwrap().version, "2.0.0");
    assert_eq!(runtime.rollback().await.unwrap().version, "1.0.0");
    runtime.keep_up().await.unwrap();
    assert_eq!(runtime.active().unwrap().version, "1.0.0");
    assert_eq!(server.requests().len(), 1);

    let runtime = setup.runtime(vec![third, second.clone(), first.clone()], net(None), vec![server.url()]);
    runtime.refresh().await.unwrap();
    runtime.keep_up().await.unwrap();
    assert_eq!(runtime.active().unwrap().version, "3.0.0");
    let home = setup.data.path().join("runtime");
    assert!(home.join(first.folder()).exists() && !home.join(second.folder()).exists());
}

#[tokio::test]
async fn https_redirects_are_followed_for_node_and_plain_http_or_local_targets_are_refused() {
    const { assert!(NODE.redirects) };
    let from = "https://mirrors.example/dist/v1.0.0/node.zip";
    assert_eq!(
        download::redirect_target(from, "https://cdn.example/files/node.zip").as_deref(),
        Some("https://cdn.example/files/node.zip")
    );
    assert_eq!(
        download::redirect_target(from, "/cdn/node.zip#frag").as_deref(),
        Some("https://mirrors.example/cdn/node.zip")
    );
    assert_eq!(
        download::redirect_target(from, "//cdn.example/node.zip").as_deref(),
        Some("https://cdn.example/node.zip")
    );
    assert_eq!(
        download::redirect_target(from, "HTTPS://cdn.example/files/node.zip").as_deref(),
        Some("https://cdn.example/files/node.zip")
    );
    assert_eq!(
        download::redirect_target(from, "/cdn/node.zip?origin=http://mirror.example#frag").as_deref(),
        Some("https://mirrors.example/cdn/node.zip?origin=http://mirror.example")
    );
    assert_eq!(
        download::redirect_target(from, "../v1.0.0/node.zip").as_deref(),
        Some("https://mirrors.example/dist/v1.0.0/node.zip")
    );
    for refused in [
        "http://cdn.example/node.zip",
        "file:///etc/passwd",
        "https://user@cdn.example/node.zip",
        "https://127.0.0.1/node.zip",
        "https://127.1/node.zip",
        "https://2130706433/node.zip",
        "https://0x7f000001/node.zip",
        "https://0177.0.0.1/node.zip",
        "https://localhost/node.zip",
        "https://sub.localhost/node.zip",
        "https://[::1]/node.zip",
        "https://[fe80::1%25lo0]/node.zip",
        "https://169.254.1.1/node.zip",
        "https://cdn.example/bad url",
    ] {
        assert_eq!(download::redirect_target(from, refused), None, "{refused}");
    }

    let setup = Setup::new();
    let (pin, _) = sample("1.0.0");
    let proxy = Server::new([
        Reply::status(302).header("Location: https://mirror.example/v1.0.0/node.zip"),
        Reply::status(502),
    ]);
    let runtime = setup.runtime(vec![pin.clone()], net(Some(proxy.url())), vec!["http://node.test".into()]);
    assert!(matches!(runtime.prepare().await, Err(Failure::Network(_))));
    let asked = proxy.requests();
    assert_eq!(asked.len(), 2);
    assert!(asked[0].starts_with("get http://node.test/"));
    assert!(asked[1].starts_with("connect mirror.example:443 "));

    let setup = Setup::new();
    let server = Server::new([Reply::status(302).header("Location: http://example.invalid/node.zip")]);
    let runtime = setup.at(&pin, &server);
    assert_eq!(runtime.prepare().await, Err(Failure::Status(302)));
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn atomic_cleanup_keeps_unrelated_files_and_two_programs_do_not_collide() {
    let setup = Setup::new();
    let (first, first_bytes) = sample("1.0.0");
    let (second, second_bytes) = sample("2.0.0");
    let (third, third_bytes) = sample("3.0.0");
    let server = Server::new([Reply::body(&second_bytes), Reply::body(&third_bytes)]);
    setup.at(&first, &server).import(&setup.local(&first_bytes)).await.unwrap();
    setup.usage.lock().unwrap().installed = 1;
    let runtime = setup.runtime(vec![second.clone(), first.clone()], net(None), vec![server.url()]);
    runtime.refresh().await.unwrap();
    runtime.keep_up().await.unwrap();
    let home = setup.data.path().join("runtime");
    let extra = home.join(first.folder()).join("keep.txt");
    fs::write(&extra, b"user").unwrap();
    let runtime = setup.runtime(vec![third.clone(), second.clone(), first.clone()], net(None), vec![server.url()]);
    runtime.refresh().await.unwrap();
    runtime.keep_up().await.unwrap();
    assert!(!home.join(first.folder()).join("node.exe").exists());
    assert_eq!(fs::read(&extra).unwrap(), b"user");
    assert!(!home.join(".fuyu-node-stage").exists());

    let page_name = "fuyu-page-v1.0.0-win-x64";
    let mut page_bin = executable();
    page_bin.extend_from_slice(b"page");
    let page_bytes = packed(&[(&format!("{page_name}/fuyu-page.exe"), &page_bin)]);
    let page_pin = Package {
        kind: &crate::page::PAGE,
        version: "1.0.0".into(),
        protocol: 1,
        target: "win-x64",
        file: format!("{page_name}.zip"),
        size: page_bytes.len() as u64,
        sha256: files::sum_of(&page_bytes),
        program_sha256: files::sum_of(&page_bin),
    };
    let page_server = Server::new([Reply::body(&page_bytes)]);
    let page_runtime = setup.runtime(vec![page_pin.clone()], net(None), vec![page_server.url()]);
    let (node_ready, page_ready) = tokio::join!(runtime.program(), page_runtime.prepare());
    assert_eq!(node_ready.unwrap().version, "3.0.0");
    assert_eq!(page_ready.unwrap().version, "1.0.0");
    assert!(!home.join(".fuyu-page-stage").exists());
}

#[tokio::test]
async fn cancelled_update_on_lock_keeps_active_program_and_cancelled_prepare_allows_remove() {
    let setup = Setup::new();
    let (old, old_bytes) = sample("1.0.0");
    let (new, new_bytes) = sample("2.0.0");
    let server = Server::new([Reply::body(&new_bytes)]);
    let previous = setup.at(&old, &server).import(&setup.local(&old_bytes)).await.unwrap();
    setup.usage.lock().unwrap().installed = 1;
    let runtime = setup.runtime(vec![new, old.clone()], net(None), vec![server.url()]);
    runtime.refresh().await.unwrap();
    assert_eq!(runtime.active(), Some(previous.clone()));

    let lock_path = setup.data.path().join("runtime/.fuyu-node.lock");
    let held_lock = fs::File::options().read(true).write(true).create(true).truncate(false).open(&lock_path).unwrap();
    crate::held::hold(&held_lock).unwrap();
    let mut state = runtime.subscribe();
    let mut prefetch = Box::pin(runtime.prefetch());
    assert!(futures::poll!(&mut prefetch).is_pending());
    timeout(Duration::from_secs(5), async {
        while !matches!(*state.borrow_and_update(), State::Downloading(_)) {
            state.changed().await.unwrap();
        }
    }).await.unwrap();
    drop(prefetch);
    timeout(Duration::from_secs(5), async {
        while matches!(*state.borrow_and_update(), State::Downloading(_)) {
            state.changed().await.unwrap();
        }
    }).await.unwrap();
    drop(held_lock);
    assert_eq!(runtime.active(), Some(previous.clone()));
    assert_eq!(runtime.status(), State::Ready(previous));

    let fresh_setup = Setup::new();
    let (response, _resume) = Reply::paused(&old_bytes);
    let paused_server = Server::new([response]);
    let fresh = fresh_setup.at(&old, &paused_server);
    let mut fresh_state = fresh.subscribe();
    let mut install = Box::pin(fresh.prepare());
    assert!(futures::poll!(&mut install).is_pending());
    received(&mut fresh_state).await;
    drop(install);
    timeout(Duration::from_secs(5), async {
        while !matches!(*fresh_state.borrow_and_update(), State::Missing) {
            fresh_state.changed().await.unwrap();
        }
    }).await.unwrap();
    fresh.remove().await.unwrap();
}

#[cfg(target_os = "macos")]
mod mac;
