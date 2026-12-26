use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Caller, Failure};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, FakeFs, Fs, Kind, Put, Read, Remove, Rename, Stat, State, Status};
use serde::Deserialize;

fn now<T>(future: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    let mut context = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut context) {
        Poll::Ready(answer) => answer,
        Poll::Pending => panic!("the fake answers at once"),
    }
}

fn me() -> Caller {
    Caller::of(&Arc::from("a"))
}

fn at(path: &str) -> At {
    At { path: path.into() }
}

#[test]
fn the_fake_behaves_like_the_files_a_plugin_sees() {
    let fs = FakeFs::default();
    let put = |text: &str| Put {
        path: "notes/x".into(),
        content: Content::Text(text.into()),
    };
    now(fs.write(me(), put("ab"))).unwrap();
    now(fs.append(me(), put("cd"))).unwrap();
    assert_eq!(fs.file("data/a/notes/x"), Some(b"abcd".to_vec()));
    let read = Read {
        path: "notes/x".into(),
        offset: 1,
        length: Some(2),
        blob: false,
    };
    let got = now(fs.read(me(), read)).unwrap();
    assert_eq!(
        (got.content, got.size),
        (Content::Bytes(Bytes(b"bc".to_vec())), 4)
    );
    let listed = now(fs.list(me(), at("notes"))).unwrap();
    assert_eq!(listed.entries[0].kind, Kind::File);
    let paths = vec!["notes".into(), "gone".into()];
    let seen = now(fs.stat(me(), Stat { paths })).unwrap();
    assert_eq!(
        (seen[0].state, seen[1].state),
        (State::Present, State::Missing)
    );
    let folder = Remove {
        path: "notes".into(),
        ..Remove::default()
    };
    assert_eq!(now(fs.remove(me(), folder)).unwrap_err().code, "bad-params");
    let moved = Rename {
        from: "notes".into(),
        to: "/out/notes".into(),
        replace: false,
    };
    now(fs.rename(me(), moved)).unwrap();
    now(fs.trash(me(), at("/out/notes"))).unwrap();
    assert_eq!(fs.trashed(), ["/out/notes"]);
    assert_eq!(
        now(fs.list(me(), at("/out/notes"))).unwrap_err().code,
        "not-found"
    );
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Before {
    state: State,
    link: bool,
}

#[test]
fn a_status_is_read_by_older_and_newer_versions_alike() {
    let old = r#"{"state":"present","kind":"file","link":true,"size":1,"modifiedMs":null,"othersCanWrite":null}"#;
    let read: Status = serde_json::from_str(old).unwrap();
    assert_eq!((read.state, read.remote, &read.real), (State::Present, false, &None));
    let new = Status {
        remote: true,
        real: Some("/Volumes/Team/x".into()),
        ..read
    };
    let written = serde_json::to_string(&new).unwrap();
    let before: Before = serde_json::from_str(&written).unwrap();
    assert_eq!((before.state, before.link), (State::Present, true));
    assert_eq!(serde_json::from_str::<Status>(&written).unwrap(), new);
}

#[test]
fn the_fake_follows_the_links_and_network_folders_it_was_told_of() {
    let fs = FakeFs::default();
    fs.put("/Volumes/Team/Tool.app/Info", "x");
    fs.put("/Volumes/Teamwork/Tool", "x");
    fs.link("/Applications/Tool.app", "/Volumes/Team/Tool.app");
    fs.on_network("/Volumes/Team");
    let paths = [
        "/Applications/Tool.app",
        "/Applications/Tool.app/Info",
        "/Volumes/Teamwork/Tool",
    ]
    .map(String::from)
    .into();
    let seen = now(fs.stat(me(), Stat { paths })).unwrap();
    let told: Vec<_> = seen
        .iter()
        .map(|one| (one.state, one.link, one.remote, one.real.as_deref()))
        .collect();
    assert_eq!(
        told,
        [
            (State::Present, true, true, Some("/Volumes/Team/Tool.app")),
            (State::Present, false, true, Some("/Volumes/Team/Tool.app/Info")),
            (State::Present, false, false, None),
        ]
    );
}

#[test]
fn the_fake_has_disks_that_do_not_answer() {
    let fs = FakeFs::default();
    fs.put("/Volumes/Team/Tool", "x");
    fs.on_network("/Volumes/Team");
    fs.silent("/Volumes/Team");
    fs.silent("/Volumes/USB");
    let paths = ["/Volumes/Team/Tool", "/Volumes/USB/Tool"].map(String::from).into();
    let seen = now(fs.stat(me(), Stat { paths })).unwrap();
    let told: Vec<_> = seen.iter().map(|one| (one.state, one.kind, one.remote)).collect();
    assert_eq!(told, [(State::Unreachable, None, true), (State::Unreachable, None, false)]);
}

#[test]
fn a_full_path_is_the_same_file_with_disk_before_it() {
    let fs = FakeFs::default();
    fs.put("/Users/me/a.txt", "hi");
    let read = |path: &str| {
        let (path, offset) = (path.into(), 0);
        let ask = Read { path, offset, length: None, blob: false };
        now(fs.read(me(), ask)).is_ok()
    };
    assert!(read("/Users/me/a.txt") && read("disk:/Users/me/a.txt"));
    assert!(!read("disk:a.txt"));
    let content = Content::Text("new".into());
    let path = "disk:/Users/me/b.txt".into();
    now(fs.write(me(), Put { path, content })).unwrap();
    assert_eq!(fs.file("/Users/me/b.txt"), Some(b"new".to_vec()));
}
