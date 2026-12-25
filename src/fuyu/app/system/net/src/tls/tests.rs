use std::{
    fs,
    future::Future,
    net::SocketAddr,
    path::Path,
    pin::pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use app_system_base::{
    blob::Blobs,
    oneshot::wait,
    place::Places,
    test_dir::TestDir,
    trace::{Tracer, silent as unseen},
};
use fuyu_system_net::tls::{Decode, Keep, Start};
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, date_time_ymd};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufStream, copy_bidirectional},
    net::{TcpListener, TcpStream},
    runtime::Runtime,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{RootCertStore, ServerConfig, pki_types::PrivatePkcs8KeyDer},
    server::TlsStream as Served,
};

use super::*;
use crate::{DataFolder, OsProxy, PacSource, SystemSource};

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

struct World {
    servers: Runtime,
    issuer: Issuer<'static, KeyPair>,
    blobs: Blobs,
    tls: Tls,
    _dir: TestDir,
}

fn network(dir: &Path) -> Net {
    let root = dir.to_owned();
    let sources = Arc::new(DataFolder(Arc::new(move |owner: &str| root.join(owner))));
    let trace: Tracer = unseen();
    Net::with_system("fuyu-test", sources, trace, Arc::new(Untouched))
}

fn trusting(roots: RootCertStore) -> ClientConfig {
    let provider = Arc::new(aws_lc_rs::default_provider());
    ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth()
}

impl World {
    fn new(name: &str) -> Self {
        let dir = TestDir::new(name);
        let servers = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let mut authority = CertificateParams::new(Vec::new()).unwrap();
        authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let key = KeyPair::generate().unwrap();
        let mut roots = RootCertStore::empty();
        roots
            .add(authority.self_signed(&key).unwrap().der().clone())
            .unwrap();
        let root = dir.path().join("data");
        fs::create_dir_all(&root).unwrap();
        let places = Places::new(Arc::new(move |owner: &str| root.join(owner)), unseen());
        let blobs = Blobs::new(dir.path().join("blobs"), places);
        let net = network(dir.path());
        Self {
            servers,
            issuer: Issuer::new(authority, key),
            tls: Tls::trusting(net, Some(blobs.clone()), trusting(roots)),
            blobs,
            _dir: dir,
        }
    }

    fn acceptor(&self, names: &[&str], until: i32) -> TlsAcceptor {
        let names: Vec<String> = names.iter().map(ToString::to_string).collect();
        let mut params = CertificateParams::new(names).unwrap();
        params.not_after = date_time_ymd(until, 1, 1);
        let key = KeyPair::generate().unwrap();
        let certificate = params.signed_by(&key, &self.issuer).unwrap();
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![certificate.der().clone()],
                PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )
            .unwrap();
        TlsAcceptor::from(Arc::new(config))
    }

    fn listen<F: Future<Output = ()> + Send + 'static>(
        &self,
        serve: impl Fn(TcpStream) -> F + Send + 'static,
    ) -> u16 {
        let listener = self.servers.block_on(TcpListener::bind("127.0.0.1:0"));
        let listener = listener.unwrap();
        let port = listener.local_addr().unwrap().port();
        self.servers.spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream));
            }
        });
        port
    }

    fn serve<F: Future<Output = ()> + Send + 'static>(
        &self,
        names: &[&str],
        serve: impl Fn(Served<TcpStream>) -> F + Clone + Send + Sync + 'static,
    ) -> u16 {
        let acceptor = self.acceptor(names, 4000);
        self.listen(move |stream| {
            let (acceptor, serve) = (acceptor.clone(), serve.clone());
            async move {
                if let Ok(stream) = acceptor.accept(stream).await {
                    serve(stream).await;
                }
            }
        })
    }

    fn connect(&self, request: Connect) -> std::result::Result<Connected, String> {
        wait(self.tls.connect("a", request)).map_err(|failure| failure.code)
    }

    fn read(&self, wish: Read) -> std::result::Result<(String, bool), String> {
        let got = wait(self.tls.read("a", wish)).map_err(|failure| failure.code)?;
        Ok((String::from_utf8_lossy(&got.data.0).into_owned(), got.end))
    }

    fn line(&self, id: u64) -> std::result::Result<(String, bool), String> {
        self.read(Read {
            id,
            line: true,
            ..Read::default()
        })
    }

    fn write(&self, id: u64, text: &str) -> std::result::Result<(), String> {
        let request = Write {
            id,
            data: fuyu_system_base::Bytes(text.into()),
        };
        wait(self.tls.write("a", request)).map_err(|failure| failure.code)
    }
}

fn here(port: u16) -> Connect {
    Connect {
        host: "127.0.0.1".to_owned(),
        port,
        ..Connect::default()
    }
}

fn is(text: &str, end: bool) -> std::result::Result<(String, bool), String> {
    Ok((text.to_owned(), end))
}

async fn echo(stream: Served<TcpStream>) {
    let mut stream = BufStream::new(stream);
    let mut line = String::new();
    while stream.read_line(&mut line).await.is_ok_and(|read| read > 0) {
        if line == "bye\r\n" {
            let _ = stream.write_all(b"last\r\nha").await;
            let _ = stream.shutdown().await;
            return;
        }
        let _ = stream.write_all(line.as_bytes()).await;
        let _ = stream.flush().await;
        line.clear();
    }
}

#[test]
fn what_is_written_arrives_and_is_read_as_lines_or_pieces() {
    let world = World::new("tls-talk");
    let port = world.serve(&["127.0.0.1"], echo);
    let Connected { id, proxied } = world.connect(here(port)).unwrap();
    assert!(!proxied);
    world.write(id, "one\r\ntwo\r\n").unwrap();
    assert_eq!(world.line(id), is("one\r\n", false));
    let most = |most, line| Read {
        id,
        most,
        line,
        ..Read::default()
    };
    assert_eq!(world.line(id), is("two\r\n", false));
    world.write(id, "three\r\n").unwrap();
    assert_eq!(world.read(most(3, true)), Err("failed".to_owned()));
    assert_eq!(world.read(most(2, false)), is("th", false));
    assert_eq!(world.line(id), is("ree\r\n", false));
    let soon = Read {
        timeout_ms: 50,
        ..most(0, true)
    };
    assert_eq!(world.read(soon), Err("timeout".to_owned()));
    world.write(id, "bye\r\n").unwrap();
    assert_eq!(world.line(id), is("last\r\n", false));
    assert_eq!(world.line(id), is("ha", true));
    assert_eq!(world.line(id), is("", true));
    let other = wait(world.tls.read("b", most(0, false)));
    assert_eq!(other.unwrap_err().code, "gone");
    world.tls.close("b", Close { id });
    assert_eq!(world.tls.open(), 1);
    world.tls.close("a", Close { id });
    assert_eq!(world.line(id), Err("gone".to_owned()));
    let long = "x".repeat(MAX_WRITE + 1);
    assert_eq!(world.write(id, &long), Err("bad-params".to_owned()));
}

#[test]
fn a_certificate_that_is_not_right_is_never_accepted() {
    let world = World::new("tls-trust");
    let good = world.serve(&["127.0.0.1", "localhost"], echo);
    assert!(world.connect(here(good)).is_ok());
    let other = world.serve(&["other.test"], echo);
    assert_eq!(world.connect(here(other)), Err("certificate".to_owned()));
    let old = world.acceptor(&["127.0.0.1"], 2001);
    let old = world.listen(move |stream| {
        let old = old.clone();
        async move { drop(old.accept(stream).await) }
    });
    assert_eq!(world.connect(here(old)), Err("certificate".to_owned()));
    let dir = TestDir::new("tls-system");
    let system = Tls::new(network(dir.path()), None);
    let refused = wait(system.connect("a", here(good))).unwrap_err();
    assert_eq!(refused.code, "certificate");
    assert_eq!((system.open(), world.tls.open()), (0, 1));
}

fn upgrading(world: &World, before: &'static [&'static str], heard: Arc<Mutex<String>>) -> u16 {
    let acceptor = world.acceptor(&["127.0.0.1"], 4000);
    world.listen(move |mut stream| {
        let (acceptor, heard) = (acceptor.clone(), Arc::clone(&heard));
        async move {
            for say in before {
                let _ = stream.write_all(say.as_bytes()).await;
                let mut byte = [0];
                while say.ends_with('\n') && stream.read_exact(&mut byte).await.is_ok() {
                    heard.lock().unwrap().push(byte[0].into());
                    if byte[0] == b'\n' {
                        break;
                    }
                }
            }
            if let Ok(stream) = acceptor.accept(stream).await {
                echo(stream).await;
            }
        }
    })
}

#[test]
fn a_connection_that_starts_in_the_clear_is_encrypted_before_the_plugin_has_it() {
    let world = World::new("tls-start");
    let heard = Arc::new(Mutex::new(String::new()));
    let cases: [(Start, &'static [&'static str], &str); 2] = [
        (
            Start::Imap,
            &["* OK hi\r\n", "* CAPABILITY X\r\na OK go\r"],
            "a STARTTLS\r\n",
        ),
        (
            Start::Smtp,
            &["220-hi\r\n220 there\r\n", "250-x\r\n250 STARTTLS\r\n", "220 go\r"],
            "EHLO [127.0.0.1]\r\nSTARTTLS\r\n",
        ),
    ];
    for (start, before, wanted) in cases {
        let port = upgrading(&world, before, Arc::clone(&heard));
        let request = Connect {
            start,
            timeout_ms: 500,
            ..here(port)
        };
        assert_eq!(world.connect(request), Err("timeout".to_owned()));
        assert_eq!(std::mem::take(&mut *heard.lock().unwrap()), wanted);
    }
    let port = {
        let acceptor = world.acceptor(&["127.0.0.1"], 4000);
        world.listen(move |stream| {
            let acceptor = acceptor.clone();
            async move {
                let mut stream = BufStream::new(stream);
                let mut line = String::new();
                let _ = stream.write_all(b"* OK hi\r\n").await;
                let _ = stream.flush().await;
                let _ = stream.read_line(&mut line).await;
                let _ = stream.write_all(b"* x\r\nA ok go\r\n").await;
                let _ = stream.flush().await;
                if let Ok(stream) = acceptor.accept(stream.into_inner()).await {
                    echo(stream).await;
                }
            }
        })
    };
    let request = Connect {
        start: Start::Imap,
        ..here(port)
    };
    let id = world.connect(request).unwrap().id;
    world.write(id, "secret\r\n").unwrap();
    assert_eq!(world.line(id), is("secret\r\n", false));
}

#[test]
fn a_server_that_will_not_encrypt_gets_nothing_more() {
    let world = World::new("tls-refused");
    for (start, before) in [
        (Start::Imap, &["* PREAUTH in\r\n"] as &'static [&'static str]),
        (Start::Imap, &["* OK hi\r\n", "a NO never\r\n"]),
        (Start::Smtp, &["554 go away\r\n"]),
        (Start::Smtp, &["220 hi\r\n", "250 x\r\n", "454 not now\r\n"]),
        (Start::Imap, &["* OK hi\r\n", "a OK go\r\n* injected\r\n"]),
        (Start::AtOnce, &["* OK hi, in the clear\r\n"]),
    ] {
        let heard = Arc::new(Mutex::new(String::new()));
        let port = upgrading(&world, before, Arc::clone(&heard));
        let request = Connect { start, ..here(port) };
        let refused = Err("no-encryption".to_owned());
        assert_eq!(world.connect(request), refused, "{before:?}");
    }
    let closed = world.servers.block_on(TcpListener::bind("127.0.0.1:0"));
    let closed = closed.unwrap().local_addr().unwrap().port();
    assert_eq!(world.connect(here(closed)), Err("refused".to_owned()));
    let hangs_up = world.listen(|stream| async move { drop(stream) });
    assert_eq!(world.connect(here(hangs_up)), Err("failed".to_owned()));
    assert_eq!(world.tls.open(), 0);
}

#[test]
fn an_attachment_goes_into_a_blob_and_the_rest_is_still_there() {
    let world = World::new("tls-keep");
    let port = world.serve(&["127.0.0.1"], |mut stream| async move {
        let plain = vec![7; 300_000];
        let packed = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, plain);
        let lines: Vec<&str> = packed
            .as_bytes()
            .chunks(76)
            .filter_map(|line| std::str::from_utf8(line).ok())
            .collect();
        let packed = lines.join("\r\n");
        let head = format!("{}\r\n", packed.len());
        for data in [head.as_bytes(), packed.as_bytes(), b")\r\nabc"] {
            let _ = stream.write_all(data).await;
        }
        let _ = stream.shutdown().await;
    });
    let id = world.connect(here(port)).unwrap().id;
    let length = world.line(id).unwrap().0.trim().parse().unwrap();
    let keep = |length| Keep {
        id,
        length,
        decode: Decode::Base64,
        ..Keep::default()
    };
    let kept = wait(world.tls.keep("a", keep(length))).unwrap();
    assert_eq!(kept.size, 300_000);
    assert_eq!(world.blobs.bytes("a", kept.blob).unwrap()[..3], [7, 7, 7]);
    assert_eq!(world.line(id), is(")\r\n", false));
    let much = wait(world.tls.keep("a", keep(u64::MAX))).unwrap_err();
    assert_eq!(much.code, "bad-params");
    let short = wait(world.tls.keep("a", keep(10))).unwrap_err();
    assert_eq!(short.code, "gone");
    assert_eq!(world.tls.open(), 0);
}

#[test]
fn connections_are_few_and_end_with_the_plugin() {
    let world = World::new("tls-owned");
    let port = world.serve(&["127.0.0.1"], echo);
    let ids: Vec<u64> = (0..MAX_OPEN)
        .map(|_| world.connect(here(port)).unwrap().id)
        .collect();
    assert_eq!(world.connect(here(port)), Err("busy".to_owned()));
    let theirs = wait(world.tls.connect("b", here(port))).unwrap().id;
    let wish = Read {
        id: ids[0],
        ..Read::default()
    };
    let mut read = Box::pin(world.tls.read("a", wish));
    let poll = pin!(&mut read).poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(poll, Poll::Pending));
    assert_eq!(world.line(ids[0]), Err("busy".to_owned()));
    world.tls.release("a");
    assert_eq!(wait(read).unwrap_err().code, "gone");
    assert_eq!(world.write(ids[1], "x\r\n"), Err("gone".to_owned()));
    assert_eq!(world.tls.open(), 1);
    assert!(world.tls.find("b", theirs).is_ok());
}

#[test]
fn a_read_that_is_given_up_loses_nothing() {
    let world = World::new("tls-dropped");
    let port = world.serve(&["127.0.0.1"], echo);
    let id = world.connect(here(port)).unwrap().id;
    let wish = Read {
        id,
        line: true,
        ..Read::default()
    };
    for _ in 0..20 {
        let mut read = Box::pin(world.tls.read("a", wish));
        let poll = pin!(&mut read).poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(poll, Poll::Pending));
        world.write(id, "kept\r\n").unwrap();
        drop(read);
        assert_eq!(world.line(id), is("kept\r\n", false));
    }
}

async fn http_proxy(mut stream: TcpStream, to: u16, seen: Arc<Mutex<Vec<String>>>) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let Ok(byte) = stream.read_u8().await else {
            return;
        };
        head.push(byte);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let allowed = head.contains("Proxy-Authorization: Basic bWU6cEBzcw==");
    seen.lock().unwrap().push(head);
    if !allowed {
        let _ = stream.write_all(b"HTTP/1.1 407 No\r\n\r\n").await;
        return;
    }
    let to = SocketAddr::from(([127, 0, 0, 1], to));
    let mut server = TcpStream::connect(to).await.unwrap();
    let mut greeting = [0; 9];
    server.read_exact(&mut greeting).await.unwrap();
    let answer = [b"HTTP/1.1 200 Fine\r\n\r\n".as_slice(), &greeting].concat();
    let _ = stream.write_all(&answer).await;
    let _ = copy_bidirectional(&mut stream, &mut server).await;
}

async fn socks_proxy(mut stream: TcpStream, to: u16, seen: Arc<Mutex<Vec<String>>>) {
    let mut hello = [0; 4];
    stream.read_exact(&mut hello).await.unwrap();
    assert_eq!(hello, [5, 2, 0, 2]);
    stream.write_all(&[5, 2]).await.unwrap();
    let mut login = [0; 9];
    stream.read_exact(&mut login).await.unwrap();
    assert_eq!(&login, b"\x01\x02me\x04p@ss");
    stream.write_all(&[1, 0]).await.unwrap();
    let mut asked = [0; 16];
    stream.read_exact(&mut asked).await.unwrap();
    seen.lock().unwrap().push(format!("{asked:?}"));
    let to = SocketAddr::from(([127, 0, 0, 1], to));
    let mut server = TcpStream::connect(to).await.unwrap();
    let bound = [5, 0, 0, 1, 1, 2, 3, 4, 5, 6];
    stream.write_all(&bound).await.unwrap();
    let _ = copy_bidirectional(&mut stream, &mut server).await;
}

#[test]
fn it_goes_through_the_proxy_the_user_has_set() {
    let world = World::new("tls-proxy");
    let acceptor = world.acceptor(&["mail.test"], 4000);
    let to = world.listen(move |stream| {
        let acceptor = acceptor.clone();
        async move {
            let mut stream = BufStream::new(stream);
            let mut line = String::new();
            let _ = stream.write_all(b"* OK hi\r\n").await;
            let _ = stream.flush().await;
            let _ = stream.read_line(&mut line).await;
            let _ = stream.write_all(b"a OK go\r\n").await;
            let _ = stream.flush().await;
            if let Ok(stream) = acceptor.accept(stream.into_inner()).await {
                echo(stream).await;
            }
        }
    });
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&seen);
    let http = world.listen(move |stream| http_proxy(stream, to, Arc::clone(&keep)));
    let keep = Arc::clone(&seen);
    let socks = world.listen(move |stream| socks_proxy(stream, to, Arc::clone(&keep)));
    let request = Connect {
        host: "Mail.test".to_owned(),
        port: 143,
        start: Start::Imap,
        ..Connect::default()
    };
    let through = |url: String| {
        let bypass = String::new();
        let manual = crate::ProxySettings::Manual { url, bypass };
        world.tls.inner.net.set_proxy(manual);
        world.connect(request.clone())
    };
    for url in [
        format!("http://me:p%40ss@127.0.0.1:{http}"),
        format!("socks5://me:p%40ss@127.0.0.1:{socks}"),
    ] {
        let connected = through(url).unwrap();
        assert!(connected.proxied);
        world.write(connected.id, "x\r\n").unwrap();
        assert_eq!(world.line(connected.id), is("x\r\n", false));
    }
    let asked = seen.lock().unwrap().clone();
    assert!(asked[0].starts_with("CONNECT mail.test:143 HTTP/1.1\r\n"));
    assert!(asked[1].starts_with("[5, 1, 0, 3, 9, 109"));
    let refused = Err("proxy".to_owned());
    assert_eq!(through(format!("http://127.0.0.1:{http}")), refused);
    assert_eq!(through("socks4://127.0.0.1:9".to_owned()), refused);
    assert_eq!(through("http://127.0.0.1:1".to_owned()), refused);
    let odd = Connect {
        proxy: ProxyChoice::Url {
            url: "ftp://x".to_owned(),
        },
        ..request.clone()
    };
    assert_eq!(world.connect(odd), Err("bad-params".to_owned()));
}
