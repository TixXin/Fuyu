use std::task::{Context, Waker};

use app_system_base::trace::{Tracer, What, silent};
use fuyu_system_base::{Contract, Parts};
use fuyu_system_net::tcp::{MAX_WAIT_MS, TcpV1};
use tokio::{io::AsyncReadExt, net::TcpListener, time::timeout};

use super::*;
use crate::DataFolder;

const LIMIT: Duration = Duration::from_secs(5);

fn service(trace: Tracer) -> Arc<TcpService> {
    let files = DataFolder(Arc::new(|_: &str| std::env::temp_dir()));
    Arc::new(TcpService::new(Net::new("tcp-test", Arc::new(files), trace)))
}

fn caller(name: &str) -> Caller {
    Caller::of(&Arc::from(name))
}

async fn pair(tcp: &dyn Tcp, name: &str) -> (u64, TcpStream) {
    let device = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = device.local_addr().unwrap().port();
    let request = Open::new("127.0.0.1", port, 5_000);
    let id = tcp.open(caller(name), request).await.unwrap().id;
    let (peer, _) = timeout(LIMIT, device.accept()).await.unwrap().unwrap();
    (id, peer)
}

#[test]
fn a_host_cannot_supply_a_port_or_a_url() {
    let host = |name: &str| host_of(&Open::new(name, 42, 100));
    assert_eq!(host("Device.Test").unwrap(), "device.test");
    assert_eq!(host("邮件.test").unwrap(), "xn--5nq051n.test");
    assert_eq!(host("127.0.0.1").unwrap(), "127.0.0.1");
    assert_eq!(host("[::1]").unwrap(), "::1");
    assert_eq!(host("2001:db8::2").unwrap(), "2001:db8::2");
    for bad in [
        "", "a b", "a\nb", "127.1", "[localhost]", "::1]", "[::1]:123", "a:1",
        "one,two", "http://host", "user@host", "host/path", "a..b", "a%0d",
    ] {
        assert!(host(bad).unwrap_err().is(Failure::BAD_PARAMS), "{bad:?}");
    }
}

#[tokio::test]
async fn wire_bytes_reach_the_device_and_only_the_endpoint_is_traced() {
    let notes = Arc::new(Mutex::new(Vec::new()));
    let seen = notes.clone();
    let tcp = service(Arc::new(move |trace| seen.lock().unwrap().push(trace)));
    let wire = TcpV1::serve(tcp);
    let client = TcpV1::proxy(wire.clone());
    let (id, mut device) = pair(client.as_ref(), "a").await;
    let port = device.local_addr().unwrap().port();
    let body = serde_json::to_vec(&serde_json::json!({"id": id, "data": "AgD/Aw=="})).unwrap();
    wire.call(caller("a"), "write", body, Parts::default()).await.unwrap();
    let mut frame = [0; 4];
    timeout(LIMIT, device.read_exact(&mut frame)).await.unwrap().unwrap();
    assert_eq!(frame, [2, 0, 255, 3]);
    device.write_all(&frame).await.unwrap();
    device.shutdown().await.unwrap();
    let mut reply = Vec::new();
    let request = Read::new(id, 2, 5_000);
    loop {
        let part = client.read(caller("a"), request).await.unwrap();
        if part.end {
            assert!(part.data.0.is_empty());
            break;
        }
        assert!((1..=2).contains(&part.data.0.len()));
        reply.extend(part.data.0);
    }
    assert_eq!(reply, frame);
    assert!(client.read(caller("a"), request).await.unwrap_err().is("gone"));
    let notes = notes.lock().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].what, What::Domain);
    assert_eq!(notes[0].plugin, "a");
    assert_eq!(notes[0].detail, format!("127.0.0.1:{port}"));
}

#[tokio::test]
async fn only_the_owner_can_use_a_handle_and_a_timed_out_read_loses_nothing() {
    let tcp = service(silent());
    let (id, mut device) = pair(tcp.as_ref(), "a").await;
    let read = Read::new(id, 1, 5_000);
    let write = Write::new(id, Bytes(vec![9]));
    assert!(tcp.read(caller("b"), read).await.unwrap_err().is("gone"));
    assert!(tcp.write(caller("b"), write).await.unwrap_err().is("gone"));
    tcp.close(caller("b"), Close::new(id)).await.unwrap();
    let soon = Read::new(id, 1, 10);
    assert!(tcp.read(caller("a"), soon).await.unwrap_err().is("timeout"));
    let mut cancelled = tcp.read(caller("a"), read);
    assert!(cancelled.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    device.write_all(&[0]).await.unwrap();
    drop(cancelled);
    assert_eq!(tcp.read(caller("a"), read).await.unwrap().data.0, [0]);
    tcp.close(caller("a"), Close::new(id)).await.unwrap();
    tcp.close(caller("a"), Close::new(id)).await.unwrap();
    assert!(tcp.read(caller("a"), read).await.unwrap_err().is("gone"));
}

#[tokio::test]
async fn a_device_reset_does_not_look_like_a_clean_eof() {
    let tcp = service(silent());
    let (id, device) = pair(tcp.as_ref(), "a").await;
    socket2::SockRef::from(&device).set_linger(Some(Duration::ZERO)).unwrap();
    drop(device);
    let read = Read::new(id, 16, 5_000);
    assert!(tcp.read(caller("a"), read).await.unwrap_err().is("gone"));
    let frame = Write::new(id, Bytes(vec![1]));
    assert!(tcp.write(caller("a"), frame).await.unwrap_err().is("gone"));
}

#[tokio::test]
async fn cancelling_an_open_returns_its_slot_even_before_the_connect_finishes() {
    let (started, arrived) = tokio::sync::oneshot::channel();
    let (resume, stop) = std::sync::mpsc::channel();
    let gate = Mutex::new(Some((started, stop)));
    let tcp = service(Arc::new(move |_| {
        if let Some((started, stop)) = gate.lock().unwrap().take() {
            let _ = started.send(());
            let _ = stop.recv_timeout(LIMIT);
        }
    }));
    let _others: Vec<_> = (1..MAX_OPEN).map(|_| tcp.reserve("a").unwrap()).collect();
    let device = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let request = Open::new("127.0.0.1", device.local_addr().unwrap().port(), MAX_WAIT_MS);
    let mut opening = tcp.open(caller("a"), request.clone());
    tokio::select! {
        _ = &mut opening => panic!("open finished before reaching the device"),
        started = timeout(LIMIT, arrived) => started.unwrap().unwrap(),
    }
    assert!(tcp.open(caller("a"), request.clone()).await.unwrap_err().is("busy"));
    drop(opening);
    resume.send(()).unwrap();
    let id = tcp.open(caller("a"), request).await.unwrap().id;
    tcp.close(caller("a"), Close::new(id)).await.unwrap();
}

#[tokio::test]
async fn waiting_does_not_block_writing_other_connections_close_or_release() {
    let tcp = service(silent());
    let (a, mut first) = pair(tcp.as_ref(), "a").await;
    let request = Read::new(a, 1, MAX_WAIT_MS);
    let mut waiting = tcp.read(caller("a"), request);
    assert!(waiting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    assert!(tcp.read(caller("a"), request).await.unwrap_err().is("busy"));
    tcp.write(caller("a"), Write::new(a, Bytes(vec![42]))).await.unwrap();
    assert_eq!(timeout(LIMIT, first.read_u8()).await.unwrap().unwrap(), 42);
    let (b, mut second) = pair(tcp.as_ref(), "b").await;
    second.write_all(&[1]).await.unwrap();
    let read = Read::new(b, 1, MAX_WAIT_MS);
    assert_eq!(tcp.read(caller("b"), read).await.unwrap().data.0, [1]);
    tcp.close(caller("a"), Close::new(a)).await.unwrap();
    assert!(timeout(LIMIT, waiting).await.unwrap().unwrap_err().is("gone"));
    let mut waiting = tcp.read(caller("b"), read);
    assert!(waiting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    tcp.release("a");
    tcp.release("b");
    assert!(timeout(LIMIT, waiting).await.unwrap().unwrap_err().is("gone"));
    let mut byte = [0];
    assert_eq!(timeout(LIMIT, second.read(&mut byte)).await.unwrap().unwrap(), 0);
}
