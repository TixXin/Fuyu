use std::{
    collections::VecDeque,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    task::{Context, Waker},
    time::Duration,
};

use app_system_base::{
    Code,
    oneshot::wait,
    test_dir::TestDir,
    trace::silent,
};
use fuyu_system_net::net::{ProxyChoice, SecretHeader};

use super::*;

type ResolverFn = Box<dyn Fn(&str) -> std::io::Result<Vec<SocketAddr>> + Send + Sync>;

struct CustomDns(ResolverFn);

impl SystemSource for CustomDns {
    fn environment(&self, _name: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy::default()
    }

    fn evaluate(&self, _source: &PacSource, _url: &str) -> Option<String> {
        None
    }

    fn resolve(&self, host: &str) -> std::io::Result<Vec<SocketAddr>> {
        (self.0)(host)
    }
}

fn net_with_dns(dir: &TestDir, dns: CustomDns, simulated_public: Option<IpAddr>) -> Net {
    let root = dir.path().to_owned();
    let sources = Arc::new(DataFolder(Arc::new(move |owner: &str| root.join(owner))));
    match simulated_public {
        Some(ip) => Net::with_simulated_public("fuyu-test", sources, silent(), Arc::new(dns), ip),
        None => Net::with_system("fuyu-test", sources, silent(), Arc::new(dns)),
    }
}

fn addrs(ips: &[&str]) -> Vec<SocketAddr> {
    ips.iter()
        .map(|ip| SocketAddr::new(ip.parse().unwrap(), 0))
        .collect()
}

fn port_of(url: &str) -> u16 {
    url.rsplit(':').next().unwrap().parse().unwrap()
}

#[test]
fn public_only_connects_to_checked_address_once_and_blocks_dns_rebinding() {
    let dir = TestDir::new("net-public-pin");
    let server = serve(|_, socket| {
        let payload = b"<title>Public</title>";
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
            payload.len()
        );
        loop {
            if socket.write_all(head.as_bytes()).is_err() || socket.write_all(payload).is_err() {
                break;
            }
            if read_request(socket).is_none() {
                break;
            }
        }
    });
    let port = port_of(&server);
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let answers = Arc::new(Mutex::new(VecDeque::from([
        addrs(&["127.0.0.1"]),
        addrs(&["10.0.0.1"]),
    ])));
    let queue = Arc::clone(&answers);
    let dns = CustomDns(Box::new(move |host| {
        assert_eq!(host, "rebind.example");
        count.fetch_add(1, Ordering::SeqCst);
        Ok(queue.lock().unwrap().pop_front().unwrap())
    }));
    let net = net_with_dns(&dir, dns, Some(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let url = format!("http://rebind.example:{port}/");

    let (result, chunks) = ask(&net, get(url.clone()).with_public_only(true));
    result.unwrap();
    assert_eq!(body(&chunks), "<title>Public</title>");
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let (second, _) = ask(&net, get(url).with_public_only(true));
    assert_eq!(second.unwrap_err().code, Code::Protected);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn public_only_rejects_non_public_literals_mixed_dns_and_bad_redirects() {
    let dir = TestDir::new("net-public-block");
    let (local, at_local) = counted("200 OK", String::new());
    let port = port_of(&local);

    let dns = CustomDns(Box::new(|host| match host {
        "loopback.example" => Ok(addrs(&["127.0.0.1"])),
        "mixed.example" => Ok(addrs(&["93.184.216.34", "10.0.0.1"])),
        "linklocal.example" => Ok(addrs(&["93.184.216.34", "169.254.169.254"])),
        "v6local.example" => Ok(addrs(&["2606:4700:4700::1111", "fe80::1"])),
        "v6private.example" => Ok(addrs(&["2606:4700:4700::1111", "fc00::1"])),
        _ => Ok(Vec::new()),
    }));
    let strict_net = net_with_dns(&dir, dns, None);
    ask(&strict_net, get(local.clone())).0.unwrap();
    assert_eq!(at_local.lock().unwrap().len(), 1);

    for blocked in [
        local.clone(),
        "http://localhost/".into(),
        "http://a.localhost/".into(),
        "http://10.0.0.1/".into(),
        "http://172.16.0.1/".into(),
        "http://192.168.1.1/".into(),
        "http://169.254.169.254/latest/meta-data/".into(),
        "http://100.64.0.1/".into(),
        "http://[::1]/".into(),
        "http://[fe80::1]/".into(),
        "http://[fc00::1]/".into(),
        "http://[::ffff:127.0.0.1]/".into(),
        format!("http://loopback.example:{port}/"),
        format!("http://mixed.example:{port}/"),
        format!("http://linklocal.example:{port}/"),
        format!("http://v6local.example:{port}/"),
        format!("http://v6private.example:{port}/"),
    ] {
        assert_eq!(
            failed(&strict_net, get(blocked.clone()).with_public_only(true)),
            Code::Protected,
            "{blocked}"
        );
    }
    assert_eq!(at_local.lock().unwrap().len(), 1);

    let (hop2, at_hop2) = counted("200 OK", String::new());
    let hop2_port = port_of(&hop2);
    let dns = CustomDns(Box::new(|host| match host {
        "hop1.example" | "hop2.example" => Ok(addrs(&["127.0.0.1"])),
        "mixed-hop.example" => Ok(addrs(&["127.0.0.1", "10.0.0.1"])),
        "private-hop.example" => Ok(addrs(&["192.168.1.1"])),
        _ => Ok(Vec::new()),
    }));
    let sim = net_with_dns(&dir, dns, Some(IpAddr::V4(Ipv4Addr::LOCALHOST)));

    let (ok_hop1, _) = counted(
        "302 Found",
        format!("Location: http://hop2.example:{hop2_port}/ok\r\n"),
    );
    let (res, chunks) = ask(
        &sim,
        get(format!("http://hop1.example:{}/start", port_of(&ok_hop1))).with_public_only(true),
    );
    res.unwrap();
    assert_eq!(body(&chunks), "ok");
    assert_eq!(at_hop2.lock().unwrap().len(), 1);

    for bad_target in [
        format!("{hop2}/literal"),
        "http://localhost/admin".into(),
        "http://169.254.169.254/meta".into(),
        format!("http://mixed-hop.example:{hop2_port}/mixed"),
        format!("http://private-hop.example:{hop2_port}/priv"),
    ] {
        let (hop1, _) = counted("302 Found", format!("Location: {bad_target}\r\n"));
        assert_eq!(
            failed(
                &sim,
                get(format!("http://hop1.example:{}/start", port_of(&hop1))).with_public_only(true),
            ),
            Code::Protected,
            "{bad_target}"
        );
    }
    assert_eq!(at_hop2.lock().unwrap().len(), 1);
}

#[test]
fn public_only_bypasses_user_proxy_rejects_named_proxy_and_cancels_on_stop() {
    let dir = TestDir::new("net-public-proxy-stop");
    let (proxy, at_proxy) = counted("200 OK", String::new());
    let dns = CustomDns(Box::new(|host| match host {
        "stall.example" => Ok(addrs(&["127.0.0.1"])),
        _ => Ok(addrs(&["10.0.0.1"])),
    }));
    let sim = net_with_dns(&dir, dns, Some(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    sim.set_proxy(ProxySettings::Manual {
        url: proxy.clone(),
        bypass: String::new(),
    });

    assert_eq!(
        failed(&sim, get("http://private.example/".into()).with_public_only(true)),
        Code::Protected
    );
    assert_eq!(
        failed(
            &sim,
            get("http://stall.example/".into())
                .with_public_only(true)
                .with_proxy(ProxyChoice::Url { url: proxy })
        ),
        Code::Invalid
    );
    assert!(at_proxy.lock().unwrap().is_empty());

    let with_secret = get("https://stall.example/".into())
        .with_public_only(true)
        .with_secret_headers(vec![SecretHeader::new(
            "Authorization".into(),
            "token".into(),
            "stall.example".into(),
        )]);
    assert_eq!(failed(&sim, with_secret), Code::Unsupported);

    let (closed, gone) = mpsc::channel();
    let stall = stalling(closed);
    let stall_url = format!("http://stall.example:{}/", port_of(&stall));
    let mut context = Context::from_waker(Waker::noop());
    let (first, arrived) = mpsc::channel();
    let mut inflight = Box::pin(sim.request(
        "a",
        get(stall_url).with_public_only(true),
        move |chunk| {
            let _ = first.send(chunk);
            Ok(())
        },
    ));
    assert!(inflight.as_mut().poll(&mut context).is_pending());
    arrived.recv_timeout(Duration::from_secs(5)).unwrap();
    sim.release("a");
    assert_eq!(wait(inflight).unwrap_err().code, Code::Gone);
    gone.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(sim.running(), 0);
}

#[test]
fn public_only_crosses_the_wire_and_refuses_loopback() {
    use fuyu_system_base::{Caller, Contract, Parts};
    use fuyu_system_net::net::NetV1;

    let dir = TestDir::new("net-public-wire");
    let wire = NetV1::serve(Arc::new(NetService(net(&dir))));
    let failure = wait(wire.call(
        Caller::of(&Arc::from("a")),
        "request",
        br#"{"url":"http://127.0.0.1:1/","publicOnly":true}"#.to_vec(),
        Parts::default(),
    ))
    .unwrap_err();
    assert!(failure.is("protected"), "{failure:?}");
}
