use std::{
    sync::atomic::{AtomicU64, Ordering},
    task::{Context, Waker},
};

use app_system_base::{
    place::Places,
    test_dir::TestDir,
    trace::{Tracer, What, silent},
};
use fuyu_system_base::{Contract, Parts};
use fuyu_system_net::ipc::{IpcV1, MAX_WAIT_MS};
use tokio::{io::AsyncReadExt, time::timeout};

use super::*;
use crate::DataFolder;

const LIMIT: Duration = Duration::from_secs(5);
static NEXT_PIPE: AtomicU64 = AtomicU64::new(1);

fn service(trace: Tracer, blobs: Option<Blobs>) -> Arc<IpcService> {
    let files = DataFolder(Arc::new(|_: &str| std::env::temp_dir()));
    Arc::new(IpcService::new(Net::new("ipc-test", Arc::new(files), trace), blobs))
}

fn blobs_in(dir: &TestDir) -> Blobs {
    let root = dir.path().to_owned();
    let places = Places::new(Arc::new(move |owner| root.join("data").join(owner)), silent());
    Blobs::new(dir.join("blobs"), places)
}

fn caller(name: &str) -> Caller {
    Caller::of(&Arc::from(name))
}

#[cfg(windows)]
struct LocalServer {
    address: String,
    server: tokio::net::windows::named_pipe::NamedPipeServer,
}

#[cfg(windows)]
impl LocalServer {
    fn start() -> Self {
        let seq = NEXT_PIPE.fetch_add(1, Ordering::Relaxed);
        let address = format!(r"\\.\pipe\fuyu-ipc-test-{}-{seq}", std::process::id());
        let server = tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(true)
            .create(&address)
            .unwrap();
        Self { address, server }
    }

    async fn accept(self) -> tokio::net::windows::named_pipe::NamedPipeServer {
        timeout(LIMIT, self.server.connect()).await.unwrap().unwrap();
        self.server
    }
}

#[cfg(target_os = "macos")]
struct LocalServer {
    address: String,
    listener: tokio::net::UnixListener,
}

#[cfg(target_os = "macos")]
impl Drop for LocalServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.address);
    }
}

#[cfg(target_os = "macos")]
impl LocalServer {
    fn start() -> Self {
        let seq = NEXT_PIPE.fetch_add(1, Ordering::Relaxed);
        let address = format!("/tmp/fuyu-ipc-{}-{seq}.sock", std::process::id());
        let _ = std::fs::remove_file(&address);
        let listener = tokio::net::UnixListener::bind(&address).unwrap();
        Self { address, listener }
    }

    async fn accept(self) -> tokio::net::UnixStream {
        let (peer, _) = timeout(LIMIT, self.listener.accept()).await.unwrap().unwrap();
        peer
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[tokio::test]
async fn wire_bytes_blobs_and_same_user_work_end_to_end() {
    let dir = TestDir::new("ipc-e2e");
    let blobs = blobs_in(&dir);
    let notes = Arc::new(Mutex::new(Vec::new()));
    let seen = notes.clone();
    let ipc = service(Arc::new(move |trace| seen.lock().unwrap().push(trace)), Some(blobs.clone()));
    let wire = IpcV1::serve(ipc);
    let client = IpcV1::proxy(wire.clone());

    let server = LocalServer::start();
    let address = server.address.clone();
    let open = client.open(caller("a"), Open::new(&address, 5_000));
    let (opened, mut peer) = tokio::join!(open, server.accept());
    let id = opened.unwrap().id;

    let body = serde_json::to_vec(&serde_json::json!({"id": id, "data": "AgD/Aw=="})).unwrap();
    wire.call(caller("a"), "write", body, Parts::default()).await.unwrap();
    let mut frame = [0; 4];
    timeout(LIMIT, peer.read_exact(&mut frame)).await.unwrap().unwrap();
    assert_eq!(frame, [2, 0, 255, 3]);

    let payload: Vec<u8> = (0..(BLOB_CHUNK * 2 + 17)).map(|i| (i % 251) as u8).collect();
    let out_blob = blobs.put("a", payload.clone()).unwrap();
    let write_task = client.write_blob(caller("a"), WriteBlob::new(id, out_blob));
    let read_peer = async {
        let mut received = vec![0; payload.len()];
        timeout(LIMIT, peer.read_exact(&mut received)).await.unwrap().unwrap();
        received
    };
    let (wrote, received) = tokio::join!(write_task, read_peer);
    wrote.unwrap();
    assert_eq!(received, payload);

    let reply_data: Vec<u8> = (0..(BLOB_CHUNK + 33)).map(|i| ((i * 7) % 253) as u8).collect();
    let send_peer = async {
        peer.write_all(&reply_data).await.unwrap();
        drop(peer);
    };
    let read_blob = client.read_blob(caller("a"), ReadBlob::new(id, MAX_BLOB, 5_000));
    let ((), kept) = tokio::join!(send_peer, read_blob);
    let kept = kept.unwrap();
    assert!(kept.end);
    assert_eq!(kept.size, reply_data.len() as u64);
    assert_eq!(blobs.read("a", kept.blob, 0, None).unwrap(), reply_data);
    assert!(client.read(caller("a"), Read::new(id, 16, 1_000)).await.unwrap_err().is("gone"));

    let notes = notes.lock().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].what, What::Domain);
    assert_eq!(notes[0].plugin, "a");
    assert_eq!(notes[0].detail, address);
}

#[tokio::test]
async fn unsupported_address_kind_and_missing_blobs_report_unsupported() {
    let ipc = service(silent(), None);
    let wrong = if cfg!(windows) { "/tmp/fuyu-unsupported.sock" } else { r"\\.\pipe\fuyu-unsupported" };
    assert!(ipc.open(caller("a"), Open::new(wrong, 1_000)).await.unwrap_err().is("unsupported"));
    assert!(ipc.read_blob(caller("a"), ReadBlob::new(1, 16, 1_000)).await.unwrap_err().is("unsupported"));
    assert!(ipc.write_blob(caller("a"), WriteBlob::new(1, 1)).await.unwrap_err().is("unsupported"));
}

#[cfg(any(windows, target_os = "macos"))]
#[tokio::test]
async fn releasing_a_plugin_mid_read_aborts_it_and_closes_the_peer() {
    let ipc = service(silent(), None);
    let server = LocalServer::start();
    let address = server.address.clone();
    let open = ipc.open(caller("a"), Open::new(&address, 5_000).with_same_user(false));
    let (opened, mut peer) = tokio::join!(open, server.accept());
    let id = opened.unwrap().id;

    let read = Read::new(id, 16, MAX_WAIT_MS);
    assert!(ipc.read(caller("b"), read).await.unwrap_err().is("gone"));
    let soon = Read::new(id, 16, 20);
    assert!(ipc.read(caller("a"), soon).await.unwrap_err().is("timeout"));

    let mut waiting = ipc.read(caller("a"), read);
    assert!(waiting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    assert!(ipc.read(caller("a"), read).await.unwrap_err().is("busy"));
    ipc.write(caller("a"), Write::new(id, Bytes(vec![7]))).await.unwrap();
    assert_eq!(timeout(LIMIT, peer.read_u8()).await.unwrap().unwrap(), 7);

    ipc.release("a");
    assert!(timeout(LIMIT, waiting).await.unwrap().unwrap_err().is("gone"));
    let mut byte = [0];
    assert_eq!(timeout(LIMIT, peer.read(&mut byte)).await.unwrap().unwrap(), 0);
}

#[cfg(any(windows, target_os = "macos"))]
#[tokio::test]
async fn cancelling_an_open_frees_its_slot() {
    let (started, arrived) = tokio::sync::oneshot::channel();
    let (resume, stop) = std::sync::mpsc::channel();
    let gate = Mutex::new(Some((started, stop)));
    let ipc = service(
        Arc::new(move |_| {
            if let Some((started, stop)) = gate.lock().unwrap().take() {
                let _ = started.send(());
                let _ = stop.recv_timeout(LIMIT);
            }
        }),
        None,
    );
    let _others: Vec<_> = (1..MAX_OPEN).map(|_| ipc.reserve("a").unwrap()).collect();
    let server = LocalServer::start();
    let request = Open::new(&server.address, MAX_WAIT_MS);
    let mut opening = ipc.open(caller("a"), request.clone());
    tokio::select! {
        _ = &mut opening => panic!("open finished before reaching the endpoint"),
        started = timeout(LIMIT, arrived) => started.unwrap().unwrap(),
    }
    assert!(ipc.open(caller("a"), request.clone()).await.unwrap_err().is("busy"));
    drop(opening);
    resume.send(()).unwrap();
    let (opened, _peer) = tokio::join!(ipc.open(caller("a"), request), server.accept());
    let id = opened.unwrap().id;
    ipc.close(caller("a"), Close::new(id)).await.unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn same_user_rejects_system_service_pipes_unless_opted_out() {
    let ipc = service(silent(), None);
    let system_pipe = [r"\\.\pipe\wkssvc", r"\\.\pipe\ntsvcs", r"\\.\pipe\lsarpc"]
        .into_iter()
        .find(|path| tokio::net::windows::named_pipe::ClientOptions::new().open(path).is_ok())
        .expect("expected at least one standard Windows service pipe");
    assert!(ipc.open(caller("a"), Open::new(system_pipe, 2_000)).await.unwrap_err().is("protected"));
    let opened = ipc
        .open(caller("a"), Open::new(system_pipe, 2_000).with_same_user(false))
        .await
        .unwrap();
    ipc.close(caller("a"), Close::new(opened.id)).await.unwrap();
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn same_user_rejects_foreign_uid_and_non_socket_files() {
    struct TempFile(String);
    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    let ipc = service(silent(), None);
    let server = LocalServer::start();
    let other_uid = unsafe { libc::geteuid() }.wrapping_add(1);
    let err = super::mac::connect_for_uid(&Address::UnixSocket(server.address.clone()), Some(other_uid))
        .await
        .unwrap_err();
    assert!(err.is("protected"));

    let link_seq = NEXT_PIPE.fetch_add(1, Ordering::Relaxed);
    let link = TempFile(format!("/tmp/fuyu-ipc-link-{}-{link_seq}.sock", std::process::id()));
    std::os::unix::fs::symlink(&server.address, &link.0).unwrap();
    let (via_link, _peer) = tokio::join!(ipc.open(caller("a"), Open::new(&link.0, 2_000)), server.accept());
    ipc.close(caller("a"), Close::new(via_link.unwrap().id)).await.unwrap();

    let seq = NEXT_PIPE.fetch_add(1, Ordering::Relaxed);
    let plain = TempFile(format!("/tmp/fuyu-ipc-plain-{}-{seq}", std::process::id()));
    std::fs::write(&plain.0, b"not a socket").unwrap();
    assert!(ipc.open(caller("a"), Open::new(&plain.0, 1_000)).await.unwrap_err().is(Failure::BAD_PARAMS));
    assert!(
        ipc.open(caller("a"), Open::new(&plain.0, 1_000).with_same_user(false))
            .await
            .unwrap_err()
            .is(Failure::BAD_PARAMS)
    );

    if unsafe { libc::geteuid() } != 0 && std::path::Path::new("/var/run/mDNSResponder").exists() {
        assert!(
            ipc.open(caller("a"), Open::new("/var/run/mDNSResponder", 2_000))
                .await
                .unwrap_err()
                .is("protected")
        );
        let opened = ipc
            .open(caller("a"), Open::new("/var/run/mDNSResponder", 2_000).with_same_user(false))
            .await
            .unwrap();
        ipc.close(caller("a"), Close::new(opened.id)).await.unwrap();
    }
}
