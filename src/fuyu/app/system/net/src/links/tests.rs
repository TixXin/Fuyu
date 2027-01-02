use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use app_system_base::{blob::Blobs, flow::Heard, trace::silent as unseen};
use futures_util::{SinkExt, StreamExt};
use fuyu_system_base::{Bytes, Caller};
use fuyu_system_net::{
    links::{Happened, codes},
    net::ProxyChoice,
};
use serde_json::from_value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::{Instant, sleep, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, accept_async, accept_hdr_async, client_async,
    tungstenite::{
        Message,
        handshake::server::{Request as HsRequest, Response as HsResponse},
        http::header::SEC_WEBSOCKET_PROTOCOL,
        protocol::CloseFrame,
    },
};

use super::*;
use crate::{Kept, OsProxy, PacSource, SystemSource};

const PHONES: &str = "@fuyu/phones";
const OTHER: &str = "@a/other";
const LONG: Duration = Duration::from_secs(20);
const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

struct Untouched;

impl SystemSource for Untouched {
    fn environment(&self, _name: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy::default()
    }

    fn evaluate(&self, _source: &PacSource, _url: &str) -> Option<String> {
        None
    }
}

type Phone = WebSocketStream<TcpStream>;

struct Bench {
    links: Links,
    service: Arc<LinksService>,
    heard: Heard,
    past: Mutex<Vec<Happened>>,
    listening: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

fn unused() -> Kept {
    Kept {
        files: crate::DataFolder(Arc::new(|_: &str| std::env::temp_dir())),
        blobs: None::<Blobs>,
        secrets: None,
    }
}

impl Bench {
    async fn new() -> Self {
        let net = Net::with_system("test", Arc::new(unused()), unseen(), Arc::new(Untouched));
        let links = Links::new(net.clone(), Tls::new(net, None), HERE);
        let bench = Self {
            service: Arc::new(LinksService(links.clone())),
            links,
            heard: Heard::default(),
            past: Mutex::default(),
            listening: Mutex::default(),
        };
        bench.comes_back().await;
        bench
    }

    async fn comes_back(&self) {
        let caller = Caller::of(&Arc::from(PHONES));
        let flow = self.service.happened(&caller, self.heard.out());
        let task = tokio::spawn(async move { drop(flow.await) });
        *self.listening.lock().unwrap() = Some(task);
        tokio::task::yield_now().await;
    }

    async fn goes_away(&self) {
        let task = self.listening.lock().unwrap().take().unwrap();
        task.abort();
        let _ = task.await;
    }

    async fn next(&self) -> Happened {
        self.next_within(LONG).await.expect("nothing happened")
    }

    async fn next_within(&self, limit: Duration) -> Option<Happened> {
        let until = Instant::now() + limit;
        loop {
            if let Some(happened) = self.oldest() {
                return Some(happened);
            }
            if Instant::now() > until {
                return None;
            }
            sleep(Duration::from_millis(5)).await;
        }
    }

    fn oldest(&self) -> Option<Happened> {
        let mut past = self.past.lock().unwrap();
        let new = self.heard.take().into_iter();
        past.extend(new.map(|value| from_value::<Happened>(value).unwrap()));
        (!past.is_empty()).then(|| past.remove(0))
    }

    async fn opens(&self, change: impl FnOnce(&mut Listen)) -> u16 {
        let mut listen = Listen::new().with_path("/ws".into()).with_health(r#"{"ok":true}"#.into());
        change(&mut listen);
        self.links.listen(PHONES, listen).await.unwrap().port
    }

    async fn joins(&self, port: u16) -> (Phone, u64) {
        let phone = phone(port).await.unwrap();
        let Happened::Accepted { link, from, .. } = self.next().await else {
            panic!("no link");
        };
        assert_eq!(from, "127.0.0.1");
        (phone, link)
    }

    async fn says(&self, link: u64, text: &str) -> Result<(), Failure> {
        let text = text.to_owned();
        self.links.send(PHONES, Send::new(link, text)).await
    }

    fn keeps(&self, link: u64) {
        let hold = Hold::new().with_link(link);
        self.links.hold(PHONES, hold).unwrap();
    }

    fn dials(&self, name: &str, port: u16, ping: &str) {
        let dial = Dial::new()
            .with_name(name.into())
            .with_url(format!("ws://127.0.0.1:{port}/room"))
            .with_ping(ping.into());
        self.links.dial(PHONES, dial).unwrap();
    }
}

async fn phone(port: u16) -> Result<Phone, String> {
    phone_at(port, "/ws").await
}

async fn phone_at(port: u16, path: &str) -> Result<Phone, String> {
    let stream = TcpStream::connect((HERE, port)).await.unwrap();
    let opened = client_async(format!("ws://127.0.0.1:{port}{path}"), stream).await;
    let (phone, _) = opened.map_err(|error| error.to_string())?;
    Ok(phone)
}

async fn hears(phone: &mut Phone) -> Option<String> {
    loop {
        match timeout(LONG, phone.next()).await.expect("silence")? {
            Ok(Message::Text(text)) => return Some(text.to_string()),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

async fn told_bye(phone: &mut Phone) -> (u16, String) {
    loop {
        match timeout(LONG, phone.next()).await.expect("silence") {
            Some(Ok(Message::Close(Some(CloseFrame { code, reason })))) => {
                return (code.into(), reason.to_string());
            }
            Some(Ok(_)) => {}
            other => panic!("no goodbye: {other:?}"),
        }
    }
}

async fn ask(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect((HERE, port)).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    let _ = timeout(LONG, stream.read_to_string(&mut answer)).await;
    answer
}

fn upgrade(path: &str, key: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n"
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_and_the_plugin_talk_and_the_last_words_arrive_before_the_goodbye() {
    let bench = Bench::new().await;
    let port = bench.opens(|_| {}).await;
    let (mut phone, link) = bench.joins(port).await;
    for at in 0..5 {
        phone.send(Message::text(format!("up {at}"))).await.unwrap();
    }
    for at in 0..5 {
        let text = format!("up {at}");
        assert_eq!(bench.next().await, Happened::message(link, text));
    }
    for at in 0..40 {
        bench.says(link, &format!("down {at}")).await.unwrap();
    }
    let close = Close::new(link, 4403, "not-paired".into());
    bench.links.close(PHONES, &close).unwrap();
    for at in 0..40 {
        assert_eq!(hears(&mut phone).await, Some(format!("down {at}")));
    }
    assert_eq!(told_bye(&mut phone).await, (4403, "not-paired".into()));
    assert_eq!(bench.says(link, "late").await.unwrap_err().code, "gone");
    assert_eq!(bench.links.list(PHONES), Vec::<u64>::new());
    assert_eq!(bench.next_within(Duration::from_millis(300)).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_one_path_opens_and_the_rest_is_answered_like_before() {
    let bench = Bench::new().await;
    let port = bench.opens(|_| {}).await;
    let good = "dGhlIHNhbXBsZSBub25jZQ==";
    let opened = ask(port, "GET /healthz HTTP/1.1\r\nHost: x\r\n\r\n").await;
    assert!(opened.starts_with("HTTP/1.1 200"), "{opened}");
    assert!(opened.contains("cache-control: no-store"), "{opened}");
    assert!(opened.ends_with("\r\n\r\n{\"ok\":true}"), "{opened}");
    for (path, key, status) in [
        ("/", good, 404),
        ("/ws?token=1", good, 404),
        ("/ws/", good, 404),
        ("/healthz", good, 404),
        ("/ws", "short", 400),
        ("/ws", "", 400),
    ] {
        let answer = ask(port, &upgrade(path, key)).await;
        let wanted = format!("HTTP/1.1 {status}");
        assert!(answer.starts_with(&wanted), "{path} {key}: {answer}");
    }
    let plain = ask(port, "GET /ws HTTP/1.1\r\nHost: x\r\n\r\n").await;
    assert!(plain.starts_with("HTTP/1.1 404"), "{plain}");
    assert_eq!(bench.links.list(PHONES), Vec::<u64>::new());
    let mut stream = TcpStream::connect((HERE, port)).await.unwrap();
    stream
        .write_all(upgrade("/ws", good).as_bytes())
        .await
        .unwrap();
    let mut head = [0; 512];
    let length = stream.read(&mut head).await.unwrap();
    let head = String::from_utf8_lossy(&head[..length]).to_ascii_lowercase();
    assert!(head.starts_with("http/1.1 101"), "{head}");
    let proof = "sec-websocket-accept: s3pplmbitxaq9kygzzhzrbk+xoo=";
    assert!(head.contains(proof), "{head}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_is_sent_away_and_one_the_plugin_keeps_stays() {
    let bench = Bench::new().await;
    let port = bench.opens(|listen| listen.hold_ms = 600).await;
    let (mut stranger, first) = bench.joins(port).await;
    let (mut slow, second) = bench.joins(port).await;
    let (mut known, third) = bench.joins(port).await;
    let more = Hold::new().with_link(second).with_for_ms(1500).with_reason("handshake timeout".into());
    bench.links.hold(PHONES, more).unwrap();
    bench.keeps(third);
    let began = Instant::now();
    assert_eq!(
        told_bye(&mut stranger).await,
        (4408, "join timeout".to_owned())
    );
    assert_eq!(bench.next().await, Happened::closed(first));
    assert_eq!(
        told_bye(&mut slow).await,
        (4408, "handshake timeout".to_owned())
    );
    assert!(began.elapsed() > Duration::from_millis(1200));
    assert_eq!(bench.next().await, Happened::closed(second));
    bench.says(third, "still here").await.unwrap();
    assert_eq!(hears(&mut known).await.as_deref(), Some("still here"));
}

#[tokio::test(flavor = "multi_thread")]
async fn too_much_from_one_place_is_turned_away() {
    let bench = Bench::new().await;
    let port = bench.opens(|listen| listen.most = 8).await;
    let mut phones = Vec::new();
    for _ in 0..6 {
        phones.push(bench.joins(port).await);
    }
    let refused = phone(port).await.unwrap_err();
    assert!(refused.contains("503"), "{refused}");
    for (_, link) in &phones {
        bench.keeps(*link);
    }
    for _ in 0..2 {
        phones.push(bench.joins(port).await);
        bench.keeps(phones.last().unwrap().1);
    }
    let full = phone(port).await.unwrap_err();
    assert!(full.contains("503"), "{full}");
    drop(phones.pop());
    let Happened::Closed { .. } = bench.next().await else {
        panic!("still there");
    };
    phones.push(bench.joins(port).await);
    let mut turned_away = 0;
    for _ in 0..40 {
        let answer = ask(port, "GET /healthz HTTP/1.1\r\nHost: x\r\n\r\n").await;
        turned_away += usize::from(answer.is_empty());
    }
    assert!((20..40).contains(&turned_away), "{turned_away}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_is_too_large_ends_the_link_and_binary_frames_work() {
    let bench = Bench::new().await;
    let port = bench.opens(|listen| listen.max_bytes = 1000).await;
    let (mut phone, link) = bench.joins(port).await;
    let fits = "é".repeat(500);
    phone.send(Message::text(fits.clone())).await.unwrap();
    assert_eq!(bench.next().await, Happened::message(link, fits));
    phone.send(Message::text("x".repeat(1001))).await.unwrap();
    assert_eq!(told_bye(&mut phone).await.0, 1009);
    assert_eq!(bench.next().await, Happened::closed(link));

    let (mut phone, link) = bench.joins(port).await;
    phone.send(Message::binary(Vec::new())).await.unwrap();
    assert_eq!(bench.next().await, Happened::binary(link, Bytes::new(Vec::new())));
    phone.send(Message::binary(vec![0, 1, 2, 255])).await.unwrap();
    assert_eq!(bench.next().await, Happened::binary(link, Bytes::new(vec![0, 1, 2, 255])));

    bench
        .links
        .send(PHONES, Send::binary(link, Bytes::new(vec![9, 8, 7])))
        .await
        .unwrap();
    match timeout(LONG, phone.next()).await.unwrap().unwrap().unwrap() {
        Message::Binary(got) => assert_eq!(got.as_ref(), &[9, 8, 7]),
        other => panic!("expected binary frame, got {other:?}"),
    }

    let both = Send::new(link, "hi".into()).with_binary(Some(Bytes::new(vec![1])));
    assert_eq!(
        bench.links.send(PHONES, both).await.unwrap_err().code,
        Failure::BAD_PARAMS
    );

    phone.send(Message::binary(vec![7; 1001])).await.unwrap();
    assert_eq!(told_bye(&mut phone).await.0, 1009);
    assert_eq!(bench.next().await, Happened::closed(link));
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_connects_and_says_nothing_is_dropped_within_seconds() {
    let bench = Bench::new().await;
    let port = bench.opens(|_| {}).await;
    let mut silent = TcpStream::connect((HERE, port)).await.unwrap();
    let mut slow = TcpStream::connect((HERE, port)).await.unwrap();
    slow.write_all(b"GET /ws HTTP/1.1\r\nHost:").await.unwrap();
    let began = Instant::now();
    for stream in [&mut silent, &mut slow] {
        let mut rest = Vec::new();
        let ended = timeout(LONG, stream.read_to_end(&mut rest)).await;
        assert!(ended.is_ok(), "still open");
    }
    assert!(began.elapsed() < Duration::from_secs(8));
}

#[tokio::test(flavor = "multi_thread")]
async fn links_and_what_arrives_wait_while_the_plugin_is_away() {
    let bench = Bench::new().await;
    let port = bench.opens(|_| {}).await;
    let (mut phone, link) = bench.joins(port).await;
    bench.keeps(link);
    bench.goes_away().await;
    for at in 0..5 {
        phone.send(Message::text(format!("{at}"))).await.unwrap();
    }
    let mut late = super::tests::phone(port).await.unwrap();
    sleep(Duration::from_millis(200)).await;
    bench.comes_back().await;
    let mut texts = Vec::new();
    let mut other = 0;
    while texts.len() < 5 || other == 0 {
        match bench.next().await {
            Happened::Message { link: on, text, .. } if on == link => texts.push(text),
            Happened::Accepted { link, .. } => other = link,
            odd => panic!("{odd:?}"),
        }
    }
    assert_eq!(texts, ["0", "1", "2", "3", "4"]);
    assert_eq!(bench.links.list(PHONES), [link, other]);
    bench.says(link, "back").await.unwrap();
    assert_eq!(hears(&mut phone).await.as_deref(), Some("back"));
    bench.says(other, "you too").await.unwrap();
    assert_eq!(hears(&mut late).await.as_deref(), Some("you too"));
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_the_plugin_off_closes_its_port_its_links_and_what_it_dials() {
    let bench = Bench::new().await;
    let relay = TcpListener::bind((HERE, 0)).await.unwrap();
    let port = bench.opens(|_| {}).await;
    let (mut phone, link) = bench.joins(port).await;
    bench.keeps(link);
    bench.dials("room", relay.local_addr().unwrap().port(), "");
    let (stream, _) = relay.accept().await.unwrap();
    let mut far = accept_async(stream).await.unwrap();
    let Happened::Dialed { .. } = bench.next().await else {
        panic!("not dialed");
    };
    bench.links.release(PHONES);
    assert_eq!(told_bye(&mut phone).await, (1001, "bridge stopped".into()));
    assert_eq!(told_bye(&mut far).await.0, 1001);
    assert!(bench.links.list(PHONES).is_empty());
    assert_eq!(bench.links.port(PHONES), None);
    let until = Instant::now() + LONG;
    while TcpListener::bind((HERE, port)).await.is_err() {
        assert!(Instant::now() < until, "the port is still held");
        sleep(Duration::from_millis(20)).await;
    }
    let again = timeout(Duration::from_millis(2500), relay.accept()).await;
    assert!(again.is_err(), "it dialed again");
    assert_eq!(bench.next_within(Duration::from_millis(100)).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_taken_port_is_told_and_a_closed_one_is_free_at_once() {
    let bench = Bench::new().await;
    let theirs = TcpListener::bind((HERE, 0)).await.unwrap();
    let taken = theirs.local_addr().unwrap().port();
    let listen = Listen::new().with_port(taken).with_path("/ws".into());
    let refused = bench.links.listen(PHONES, listen.clone()).await;
    assert_eq!(refused.unwrap_err().code, codes::TAKEN);
    drop(theirs);
    for _ in 0..3 {
        let open = bench.links.listen(PHONES, listen.clone()).await.unwrap();
        assert_eq!(open.port, taken);
    }
    assert_eq!(bench.links.port(PHONES), Some(taken));
    bench.links.unlisten(PHONES).await;
    drop(TcpListener::bind((HERE, taken)).await.unwrap());
    for path in ["", "ws", "/ws?a", "/a b", "/healthz"] {
        let odd = Listen::new().with_path(path.into());
        let refused = bench.links.listen(PHONES, odd).await.unwrap_err();
        assert_eq!(refused.code, Failure::BAD_PARAMS, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_plugin_cannot_touch_the_links() {
    let bench = Bench::new().await;
    let port = bench.opens(|_| {}).await;
    let (mut phone, link) = bench.joins(port).await;
    let text = "not mine".to_owned();
    let sent = bench.links.send(OTHER, Send::new(link, text)).await;
    assert_eq!(sent.unwrap_err().code, "gone");
    let hold = Hold::new().with_link(link);
    assert_eq!(bench.links.hold(OTHER, hold).unwrap_err().code, "gone");
    let close = Close::new(link, 1000, String::new());
    bench.links.close(OTHER, &close).unwrap();
    bench.links.unlisten(OTHER).await;
    bench.links.release(OTHER);
    assert!(bench.links.list(OTHER).is_empty());
    bench.says(link, "mine").await.unwrap();
    assert_eq!(hears(&mut phone).await.as_deref(), Some("mine"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dialed_link_comes_back_later_each_time_until_it_is_kept() {
    let bench = Bench::new().await;
    let relay = TcpListener::bind((HERE, 0)).await.unwrap();
    bench.dials("room", relay.local_addr().unwrap().port(), "");
    let mut last = Instant::now();
    let mut waits = Vec::new();
    for keeps in [false, false, true, false] {
        let (stream, _) = timeout(LONG, relay.accept()).await.unwrap().unwrap();
        waits.push(last.elapsed().as_secs_f32().round() as u32);
        let mut far = accept_async(stream).await.unwrap();
        let Happened::Dialed { link, name, .. } = bench.next().await else {
            panic!("not dialed");
        };
        assert_eq!(name, "room");
        if keeps {
            bench.keeps(link);
        }
        far.send(Message::text("last")).await.unwrap();
        drop(far);
        last = Instant::now();
        let text = "last".to_owned();
        assert_eq!(bench.next().await, Happened::message(link, text));
        assert_eq!(bench.next().await, Happened::closed(link));
    }
    assert_eq!(waits, [0, 1, 2, 1]);
    let hang_up = HangUp::new("room".into());
    bench.links.hang_up(PHONES, &hang_up);
    let again = timeout(Duration::from_millis(3000), relay.accept()).await;
    assert!(again.is_err(), "it dialed again");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_that_does_not_answer_is_told_and_only_links_are_dialed() {
    let bench = Bench::new().await;
    let nobody = TcpListener::bind((HERE, 0)).await.unwrap();
    let port = nobody.local_addr().unwrap().port();
    drop(nobody);
    bench.dials("room", port, "");
    let name = "room".to_owned();
    assert_eq!(bench.next().await, Happened::failed(name));
    for url in [
        "https://relay.test/",
        "ws://",
        "relay.test",
        "wss://user:pass@relay.test/",
        "file:///c:/x",
    ] {
        let dial = Dial::new().with_name("odd".into()).with_url(url.into());
        let refused = bench.links.dial(PHONES, dial).unwrap_err();
        assert_eq!(refused.code, Failure::BAD_PARAMS, "{url}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn wss_never_falls_back_to_plain_text() {
    let bench = Bench::new().await;
    let relay = TcpListener::bind((HERE, 0)).await.unwrap();
    let dial = Dial::new()
        .with_name("room".into())
        .with_url(format!("wss://127.0.0.1:{}/", relay.local_addr().unwrap().port()));
    bench.links.dial(PHONES, dial).unwrap();
    let (mut stream, _) = relay.accept().await.unwrap();
    let mut first = [0; 3];
    stream.read_exact(&mut first).await.unwrap();
    assert_eq!(first[..2], [22, 3], "not a TLS greeting");
    stream.write_all(b"HTTP/1.1 101 OK\r\n\r\n").await.unwrap();
    let name = "room".to_owned();
    assert_eq!(bench.next().await, Happened::failed(name));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_that_went_silent_is_found_out_and_one_that_answers_stays() {
    let bench = Bench::new().await;
    let port = bench.opens(|listen| listen.ping_ms = 1).await;
    let relay = TcpListener::bind((HERE, 0)).await.unwrap();
    let (asleep, first) = bench.joins(port).await;
    let (mut awake, second) = bench.joins(port).await;
    bench.keeps(first);
    bench.keeps(second);
    let dial = Dial::new()
        .with_name("room".into())
        .with_url(format!("ws://127.0.0.1:{}/", relay.local_addr().unwrap().port()))
        .with_ping("are you there".into())
        .with_ping_ms(1);
    bench.links.dial(PHONES, dial).unwrap();
    let (stream, _) = relay.accept().await.unwrap();
    let mut far = accept_async(stream).await.unwrap();
    let reading = tokio::spawn(async move { hears(&mut awake).await });
    let heard = tokio::spawn(async move { (hears(&mut far).await, far) });
    let Happened::Dialed { .. } = bench.next().await else {
        panic!("not dialed");
    };
    assert_eq!(bench.next().await, Happened::closed(first));
    let (heard, _far) = heard.await.unwrap();
    assert_eq!(heard.as_deref(), Some("are you there"));
    assert!(bench.links.list(PHONES).contains(&second));
    bench.says(second, "good").await.unwrap();
    assert_eq!(reading.await.unwrap().as_deref(), Some("good"));
    drop(asleep);
}

#[tokio::test]
async fn a_closed_link_needs_no_waiting_task_and_release_discards_old_events() {
    let bench = Bench::new().await;
    bench.goes_away().await;
    let book = &bench.links.book;
    let disconnect = || {
        let ends = book.add(PHONES, book::Way::Accepted(HERE.into()), None);
        book.finished(ends.id);
        ends.id
    };
    disconnect();
    bench.links.release(PHONES);
    let limit = MAX_ACCEPTED as usize + MAX_DIALS;
    let ids: Vec<_> = (0..=limit).map(|_| disconnect()).collect();
    bench.comes_back().await;
    for &link in &ids[1..] {
        assert_eq!(bench.next().await, Happened::closed(link));
    }
    assert!(bench.oldest().is_none());
}

#[tokio::test]
async fn peer_disconnect_finishes_even_when_the_subscription_is_gone() {
    use tokio_tungstenite::tungstenite::protocol::Role;

    let bench = Bench::new().await;
    let book = Arc::clone(&bench.links.book);
    let ends = book.add(PHONES, book::Way::Accepted(HERE.into()), None);
    let link = ends.id;
    let talk = talk::Talk {
        book,
        owner: PHONES.to_owned(),
        manner: talk::Manner { ping: LONG, says: String::new(), strange: false },
        ends,
    };
    let (local, peer) = tokio::io::duplex(1024);
    let stream = WebSocketStream::from_raw_socket(local, Role::Server, None).await;
    let first = Happened::accepted(link, HERE.to_string());
    let task = tokio::spawn(talk.run(stream, first.clone()));
    assert_eq!(bench.next().await, first);
    bench.goes_away().await;
    drop(peer);
    timeout(Duration::from_secs(5), task).await.unwrap().unwrap();
    assert!(bench.links.list(PHONES).is_empty());
    bench.comes_back().await;
    assert_eq!(bench.next().await, Happened::closed(link));
}

#[tokio::test(flavor = "multi_thread")]
async fn dial_sends_headers_and_subprotocols_and_rejects_bad_parameters() {
    let bench = Bench::new().await;
    let server = TcpListener::bind((HERE, 0)).await.unwrap();
    let port = server.local_addr().unwrap().port();

    let base = || {
        Dial::new()
            .with_name("ha".into())
            .with_url(format!("ws://127.0.0.1:{port}/ws"))
    };
    for bad in [
        base().with_headers(vec![("Host".into(), "evil.test".into())]),
        base().with_headers(vec![("Sec-WebSocket-Key".into(), "abc".into())]),
        base().with_headers(vec![("Authorization".into(), "bad\r\nline".into())]),
        base().with_protocols(vec!["".into()]),
        base().with_protocols(vec!["a,b".into()]),
        base().with_protocols(vec!["v1".into(), "v1".into()]),
        base().with_proxy(ProxyChoice::Url { url: "ftp://127.0.0.1:8080".into() }),
    ] {
        let err = bench.links.dial(PHONES, bad.clone()).unwrap_err();
        assert_eq!(err.code, Failure::BAD_PARAMS, "{bad:?}");
    }

    let dial = Dial::new()
        .with_name("ha".into())
        .with_url(format!("ws://127.0.0.1:{port}/api/websocket"))
        .with_headers(vec![
            ("Authorization".into(), "Bearer ha-token".into()),
            ("X-Device".into(), "lamp".into()),
        ])
        .with_protocols(vec!["ha.v1".into(), "json".into()])
        .with_proxy(ProxyChoice::Direct);
    bench.links.dial(PHONES, dial).unwrap();

    let (stream, _) = timeout(LONG, server.accept()).await.unwrap().unwrap();
    let seen_headers = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&seen_headers);
    let mut peer = accept_hdr_async(stream, move |req: &HsRequest, mut res: HsResponse| {
        let get = |key: &str| {
            req.headers()
                .get(key)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_owned()
        };
        *record.lock().unwrap() = vec![
            req.uri().path().to_owned(),
            get("authorization"),
            get("x-device"),
            get("sec-websocket-protocol"),
        ];
        res.headers_mut()
            .insert(SEC_WEBSOCKET_PROTOCOL, "ha.v1".parse().unwrap());
        Ok(res)
    })
    .await
    .unwrap();

    let Happened::Dialed { link, name, .. } = bench.next().await else {
        panic!("expected dialed");
    };
    assert_eq!(name, "ha");
    assert_eq!(
        *seen_headers.lock().unwrap(),
        vec!["/api/websocket", "Bearer ha-token", "lamp", "ha.v1, json"]
    );

    peer.send(Message::binary(vec![0xaa, 0xbb])).await.unwrap();
    assert_eq!(
        bench.next().await,
        Happened::binary(link, Bytes::new(vec![0xaa, 0xbb]))
    );
    bench
        .links
        .send(PHONES, Send::binary(link, Bytes::new(vec![0xcc])))
        .await
        .unwrap();
    match timeout(LONG, peer.next()).await.unwrap().unwrap().unwrap() {
        Message::Binary(data) => assert_eq!(data.as_ref(), &[0xcc]),
        other => panic!("expected binary, got {other:?}"),
    }
    bench.links.hang_up(PHONES, &HangUp::new("ha".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn dial_routes_through_an_explicit_proxy_when_system_proxy_is_blocked() {
    let ws_server = TcpListener::bind((HERE, 0)).await.unwrap();
    let ws_port = ws_server.local_addr().unwrap().port();

    let bad_proxy = TcpListener::bind((HERE, 0)).await.unwrap();
    let bad_port = bad_proxy.local_addr().unwrap().port();
    drop(bad_proxy);

    let good_proxy = TcpListener::bind((HERE, 0)).await.unwrap();
    let good_port = good_proxy.local_addr().unwrap().port();
    let tunnel_seen = Arc::new(Mutex::new(String::new()));
    let tunnel_record = Arc::clone(&tunnel_seen);
    let proxy_task = tokio::spawn(async move {
        let (mut client, _) = good_proxy.accept().await.unwrap();
        let mut buf = Vec::new();
        while !buf.ends_with(b"\r\n\r\n") {
            buf.push(client.read_u8().await.unwrap());
        }
        let first_line = String::from_utf8_lossy(&buf)
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        *tunnel_record.lock().unwrap() = first_line;
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .unwrap();
        let mut upstream = TcpStream::connect((HERE, ws_port)).await.unwrap();
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
    });

    let bench = Bench::new().await;
    bench.links.net.set_proxy(crate::ProxySettings::Manual {
        url: format!("http://127.0.0.1:{bad_port}"),
        bypass: String::new(),
    });

    let user_dial = Dial::new()
        .with_name("home".into())
        .with_url(format!("ws://device.home.arpa:{ws_port}/ws"));
    bench.links.dial(PHONES, user_dial).unwrap();
    assert_eq!(bench.next().await, Happened::failed("home".into()));

    let proxied_dial = Dial::new()
        .with_name("home".into())
        .with_url(format!("ws://device.home.arpa:{ws_port}/ws"))
        .with_proxy(ProxyChoice::Url {
            url: format!("http://127.0.0.1:{good_port}"),
        });
    bench.links.dial(PHONES, proxied_dial).unwrap();

    let (stream, _) = timeout(LONG, ws_server.accept()).await.unwrap().unwrap();
    let mut peer = accept_async(stream).await.unwrap();
    let Happened::Dialed { link, name, .. } = bench.next().await else {
        panic!("expected dialed via proxy");
    };
    assert_eq!(name, "home");
    assert_eq!(
        *tunnel_seen.lock().unwrap(),
        format!("CONNECT device.home.arpa:{ws_port} HTTP/1.1")
    );
    peer.send(Message::text("proxied")).await.unwrap();
    assert_eq!(bench.next().await, Happened::message(link, "proxied".into()));
    bench.links.hang_up(PHONES, &HangUp::new("home".into()));
    proxy_task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn empty_text_messages_are_delivered_and_pings_do_not_spend_stranger_pace() {
    let bench = Bench::new().await;
    let port = bench.opens(|_| {}).await;
    let (mut phone, link) = bench.joins(port).await;
    let started = Instant::now();
    for _ in 0..30 {
        phone.send(Message::Ping(Default::default())).await.unwrap();
    }
    phone.send(Message::text("")).await.unwrap();
    phone.send(Message::text("after")).await.unwrap();
    assert_eq!(bench.next().await, Happened::message(link, String::new()));
    assert_eq!(bench.next().await, Happened::message(link, "after".into()));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn plain_ws_dial_uses_http_proxy_instead_of_https_proxy() {
    struct SplitProxy {
        http: String,
        https: String,
    }

    impl SystemSource for SplitProxy {
        fn environment(&self, name: &str) -> Option<String> {
            match name {
                "HTTP_PROXY" => Some(self.http.clone()),
                "HTTPS_PROXY" => Some(self.https.clone()),
                _ => None,
            }
        }

        fn detect(&self) -> OsProxy {
            OsProxy::default()
        }

        fn evaluate(&self, _source: &PacSource, _url: &str) -> Option<String> {
            None
        }
    }

    let ws_server = TcpListener::bind((HERE, 0)).await.unwrap();
    let ws_port = ws_server.local_addr().unwrap().port();
    let dead = TcpListener::bind((HERE, 0)).await.unwrap();
    let bad_port = dead.local_addr().unwrap().port();
    drop(dead);

    let http_proxy = TcpListener::bind((HERE, 0)).await.unwrap();
    let http_port = http_proxy.local_addr().unwrap().port();
    let proxy_task = tokio::spawn(async move {
        let (mut client, _) = http_proxy.accept().await.unwrap();
        let mut buf = Vec::new();
        while !buf.ends_with(b"\r\n\r\n") {
            buf.push(client.read_u8().await.unwrap());
        }
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .unwrap();
        let mut upstream = TcpStream::connect((HERE, ws_port)).await.unwrap();
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
    });

    let net = Net::with_system(
        "test",
        Arc::new(unused()),
        unseen(),
        Arc::new(SplitProxy {
            http: format!("http://127.0.0.1:{http_port}"),
            https: format!("http://127.0.0.1:{bad_port}"),
        }),
    );
    let links = Links::new(net.clone(), Tls::new(net, None), HERE);
    let service = Arc::new(LinksService(links.clone()));
    let heard = Heard::default();
    let caller = Caller::of(&Arc::from(OTHER));
    let flow = service.happened(&caller, heard.out());
    let listening = tokio::spawn(async move { drop(flow.await) });
    sleep(Duration::from_millis(30)).await;

    let dial = Dial::new()
        .with_name("plain".into())
        .with_url(format!("ws://device.home.arpa:{ws_port}/ws"));
    links.dial(OTHER, dial).unwrap();

    let (stream, _) = timeout(LONG, ws_server.accept()).await.unwrap().unwrap();
    let _peer = accept_async(stream).await.unwrap();
    let until = Instant::now() + LONG;
    let mut dialed = false;
    while !dialed {
        for raw in heard.take() {
            let ev: Happened = from_value(raw).unwrap();
            assert!(!matches!(ev, Happened::Failed { .. }), "ws dial hit wrong proxy: {ev:?}");
            if matches!(ev, Happened::Dialed { .. }) {
                dialed = true;
            }
        }
        if !dialed {
            assert!(Instant::now() < until, "timed out waiting for ws dial");
            sleep(Duration::from_millis(10)).await;
        }
    }
    links.hang_up(OTHER, &HangUp::new("plain".into()));
    listening.abort();
    proxy_task.abort();
}
