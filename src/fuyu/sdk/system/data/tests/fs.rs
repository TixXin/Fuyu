use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Caller, Failure};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, FakeFs, Fs, Kind, Put, Read, Remove, Rename, Stat, State};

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
