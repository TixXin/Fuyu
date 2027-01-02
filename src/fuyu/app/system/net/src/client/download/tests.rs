use std::{
    fs,
    future::Future,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    task::{Context, Waker},
    thread,
};

use app_system_base::{Code, flow::Heard, oneshot::wait, test_dir::TestDir, trace::silent};
use fuyu_system_base::{Caller, Contract, Parts};
use fuyu_system_net::net::{FakeNet, NetV1};

use super::*;
use crate::DataFolder;

fn local(reply: impl FnOnce(String, TcpStream) + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        let lines = BufReader::new(&socket)
            .lines()
            .map_while(std::result::Result::ok)
            .take_while(|s| !s.is_empty())
            .collect::<Vec<_>>();
        reply(lines.join("\n").to_ascii_lowercase(), socket);
    });
    format!("http://{address}/file")
}

fn setup(dir: &TestDir) -> Net {
    let root = dir.path().to_owned();
    let source = DataFolder(Arc::new(move |plugin| root.join(plugin)));
    Net::new("download", Arc::new(source), silent())
}

fn abc(url: String) -> Download {
    Download {
        urls: vec![url],
        path: "file".into(),
        size: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
    }
}

#[test]
fn a_broken_transfer_resumes_but_only_a_verified_file_replaces_its_predecessor() {
    let dir = TestDir::new("download");
    let net = setup(&dir);
    let heard = Heard::default();
    fs::create_dir(dir.join("a")).unwrap();
    fs::write(dir.join("a/file"), b"old").unwrap();
    let first = local(|_, mut stream| {
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab")
            .unwrap();
    });
    assert!(wait(net.download("a", abc(first), heard.out())).is_err());
    assert_eq!(fs::read(dir.join("a/file")).unwrap(), b"old");
    let next = local(|head, mut stream| {
        assert!(head.contains("range: bytes=2-"));
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-2/3\r\nContent-Length: 1\r\n\r\nc").unwrap();
    });
    wait(net.download("a", abc(next), heard.out())).unwrap();
    assert_eq!(fs::read(dir.join("a/file")).unwrap(), b"abc");
    let steps = heard.take();
    assert!(
        steps
            .iter()
            .any(|s| s["received"] == 2 && s["done"] == false)
    );
    assert_eq!(steps.last().unwrap()["done"], true);
    for (body, code) in [("bad", Code::Damaged), ("too big", Code::Invalid)] {
        let url = local(move |_, mut stream| {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        assert_eq!(
            wait(net.download("a", abc(url), heard.out()))
                .unwrap_err()
                .code,
            code
        );
        assert_eq!(fs::read(dir.join("a/file")).unwrap(), b"abc");
    }
}

#[test]
fn releasing_or_dropping_stops_a_stalled_download_only_for_its_owner() {
    let dir = TestDir::new("stop-download");
    let net = setup(&dir);
    for how in ["cancel", "disable", "drop"] {
        let (ready, started) = mpsc::channel();
        let (closed, end) = mpsc::channel();
        let url = local(move |_, socket| {
            socket
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            ready.send(()).unwrap();
            closed
                .send(
                    BufReader::new(socket)
                        .fill_buf()
                        .is_ok_and(|b| b.is_empty()),
                )
                .unwrap();
        });
        let mut call = Box::pin(net.download("a", abc(url), Heard::default().out()));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(call.as_mut().poll(&mut cx).is_pending());
        started.recv_timeout(Duration::from_secs(10)).unwrap();
        net.release("b");
        assert!(call.as_mut().poll(&mut cx).is_pending());
        assert!(!net.cancel_download("b", "file"));
        match how {
            "drop" => drop(call),
            "cancel" => {
                assert!(net.cancel_download("a", "file"));
                assert_eq!(wait(call).unwrap_err().code, Code::Gone);
            }
            _ => {
                net.release("a");
                assert_eq!(wait(call).unwrap_err().code, Code::Gone);
            }
        }
        assert!(end.recv_timeout(Duration::from_secs(10)).unwrap());
        assert!(!dir.join("a/file").exists());
    }
}

#[test]
fn the_fake_download_crosses_the_same_wire() {
    let fake = Arc::new(FakeNet::default());
    let net = NetV1::proxy(NetV1::serve(fake.clone()));
    let ask = abc("https://example.invalid/".into());
    fake.answer_download(Ok(vec![Progress {
        received: 3,
        total: Some(3),
        done: true,
    }]));
    let heard = Heard::default();
    wait(net.download(Caller::default(), ask.clone(), heard.out())).unwrap();
    assert_eq!(heard.take()[0]["received"], 3);
    assert_eq!(fake.downloads().as_slice(), std::slice::from_ref(&ask));
    assert!(!wait(net.cancel_download(Caller::default(), "file".into())).unwrap());
    assert_eq!(fake.cancelled_downloads(), ["file"]);
    let missing = wait(net.download(Caller::default(), ask, Out::new(Parts::default())));
    assert!(missing.unwrap_err().is("unreachable"));
}

#[test]
fn a_server_ignoring_range_replaces_the_partial_and_a_false_range_never_appends() {
    let dir = TestDir::new("download-fallback");
    let net = setup(&dir);
    let first = local(|_, mut stream| {
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\na")
            .unwrap();
    });
    let run = |url| wait(net.download("a", abc(url), Heard::default().out()));
    assert!(run(first).is_err());
    let wrong = local(|head, mut stream| {
        assert!(head.contains("range: bytes=1-"));
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-2/3\r\nContent-Length: 3\r\n\r\nabc").unwrap();
    });
    assert!(run(wrong).is_err());
    assert!(!dir.join("a/file").exists());
    let fresh = local(|head, mut stream| {
        assert!(head.contains("range: bytes=1-"));
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc")
            .unwrap();
    });
    run(fresh).unwrap();
    assert_eq!(fs::read(dir.join("a/file")).unwrap(), b"abc");
}

#[test]
fn a_bad_mirror_cannot_win_and_paths_cannot_leave_the_data_folder() {
    let dir = TestDir::new("download-mirror");
    let net = setup(&dir);
    let mut bad = abc("http://127.0.0.1:1".into());
    bad.path = "../out".into();
    let result = wait(net.download("a", bad, Heard::default().out()));
    assert_eq!(result.unwrap_err().code, Code::Invalid);
    assert!(!dir.join("out").exists());
    let (send, take) = mpsc::channel();
    let mut ask = abc(local(move |_, mut socket| {
        let _ = socket.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        let _ = send.send(());
    }));
    ask.urls.push(local(move |_, mut socket| {
        take.recv_timeout(Duration::from_secs(10)).unwrap();
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc")
            .unwrap();
    }));
    wait(net.download("a", ask, Heard::default().out())).unwrap();
    assert_eq!(fs::read(dir.join("a/file")).unwrap(), b"abc");
}

#[test]
fn a_locked_partial_reports_busy_and_recovers_after_a_brief_mac_linger() {
    let dir = TestDir::new("download-lock");
    let net = setup(&dir);
    let heard = Heard::default();
    let first = local(|_, mut stream| {
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab")
            .unwrap();
    });
    assert!(wait(net.download("a", abc(first), heard.out())).is_err());
    let part = fs::read_dir(dir.join("a"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(".fuyu-part-"))
        })
        .unwrap();
    let lock = fs::File::options().read(true).write(true).open(&part).unwrap();
    lock.try_lock().unwrap();
    let busy = wait(net.download("a", abc("http://127.0.0.1:1".into()), heard.out())).unwrap_err();
    assert_eq!(busy.code, Code::Busy);
    #[cfg(target_os = "macos")]
    {
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(40));
            drop(lock);
        });
        let next = local(|head, mut stream| {
            assert!(head.contains("range: bytes=2-"));
            stream
                .write_all(
                    b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-2/3\r\nContent-Length: 1\r\n\r\nc",
                )
                .unwrap();
        });
        wait(net.download("a", abc(next), heard.out())).unwrap();
        release.join().unwrap();
        assert_eq!(fs::read(dir.join("a/file")).unwrap(), b"abc");
    }
    #[cfg(not(target_os = "macos"))]
    drop(lock);
}
