use app_system_base::{
    flow::{Heard, begin},
    trace::silent as unseen,
};
use fuyu_system_base::Caller;
use serde::Deserialize;
use tokio::{net::UdpSocket, time::Instant};

use super::{
    dns::{BrowseTarget, IncomingData, PTR, Query, Question, read_query, read_response},
    *,
};
use crate::{DataFolder, OsProxy, PacSource, SystemSource};

const PHONES: &str = "@fuyu/phones";
const LONG: Duration = Duration::from_secs(20);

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

fn net() -> Net {
    let files = DataFolder(Arc::new(|_: &str| std::env::temp_dir()));
    Net::with_system("test", Arc::new(files), unseen(), Arc::new(Untouched))
}

fn card(name: &str, address: &str) -> Card {
    Card::new().with_name(name.into()).with_address(address.into())
}

#[derive(Deserialize)]
struct Asked {
    what: String,
    query: String,
    group: Option<String>,
    one: Option<String>,
}

#[derive(Deserialize)]
struct OldService {
    kind: String,
    instance: String,
    host: String,
    port: u16,
    txt: Vec<String>,
    addresses: Vec<Ipv4Addr>,
}

#[derive(Deserialize)]
struct Samples {
    service: OldService,
    announced: String,
    goodbye: String,
    queries: Vec<Asked>,
}

fn samples() -> (Samples, Service) {
    let samples: Samples = serde_json::from_str(include_str!("samples/old-mdns.json")).unwrap();
    let old = &samples.service;
    let service = Service {
        kind: old.kind.clone(),
        instance: old.instance.clone(),
        host: old.host.clone(),
        port: old.port,
        txt: old.txt.clone(),
    };
    (samples, service)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    let pairs = (0..text.len()).step_by(2);
    let bytes = pairs.map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap());
    bytes.collect()
}

#[test]
fn every_packet_is_the_one_the_old_version_sends() {
    let (samples, service) = samples();
    let at = &samples.service.addresses;
    let whole = service.whole(at);
    assert_eq!(hex(&whole.bytes(None)), samples.announced);
    assert_eq!(hex(&whole.with_ttl(0).bytes(None)), samples.goodbye);
    for asked in samples.queries {
        let query = read_query(&unhex(&asked.query)).unwrap();
        let reply = service.reply(&query.questions, at);
        let group = reply.as_ref().map(|reply| hex(&reply.bytes(None)));
        assert_eq!(group, asked.group, "{}", asked.what);
        let one = reply.map(|reply| hex(&reply.with_ttl(10).bytes(Some(&query))));
        assert_eq!(one, asked.one, "{}", asked.what);
    }
}

#[test]
fn a_broken_packet_is_not_a_question() {
    let (samples, _) = samples();
    let good = unhex(&samples.queries[0].query);
    for length in 0..good.len() {
        assert_eq!(read_query(&good[..length]), None, "{length}");
    }
    let with = |at: usize, bytes: &[u8]| {
        let mut packet = good.clone();
        packet[at..at + bytes.len()].copy_from_slice(bytes);
        read_query(&packet)
    };
    assert_eq!(with(2, &[0x80]), None, "an answer");
    assert_eq!(with(4, &[0, 0]), None, "no question");
    assert_eq!(with(4, &[255, 255]), None, "too many");
    assert_eq!(with(12, &[0xc0, 12]), None, "a name inside itself");
    assert_eq!(with(12, &[0xc0, 255]), None, "a name outside");
    assert_eq!(with(12, &[0x80]), None, "an odd length");
    let mut pointing = vec![0, 7, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
    pointing.extend(b"\x01a\x02bc\x00\x00\x0c\x00\x01");
    pointing.extend(b"\x01x\xc0\x0e\x00\x0c\x80\x01");
    let question = |name: &str| Question {
        name: name.into(),
        kind: PTR,
    };
    let questions = vec![question("a.bc"), question("x.bc")];
    assert_eq!(read_query(&pointing), Some(Query { id: 7, questions }));
}

#[test]
fn only_the_home_network_is_told() {
    let internal = card("Ethernet 9", "192.168.9.9").with_internal(true);
    let cards = [
        card("Wi-Fi", "192.168.1.5"),
        card("Tailscale", "100.101.2.3"),
        card("Internet", "8.8.8.8"),
        card("docker0", "172.17.0.1"),
        card("utun3", "10.1.1.1"),
        internal,
        card("Ethernet", "10.0.0.7"),
        card("Ethernet", "10.0.0.7"),
        card("Ethernet 2", "172.16.0.1"),
        card("Ethernet 3", "172.31.0.1"),
        card("Ethernet 4", "10.0.0.8"),
    ];
    let told: Vec<String> = cards::told_on(&cards)
        .iter()
        .map(|at| at.to_string())
        .collect();
    assert_eq!(
        told,
        ["192.168.1.5", "10.0.0.7", "172.16.0.1", "172.31.0.1"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_answered_until_the_plugin_is_quiet_or_off() {
    let (samples, service) = samples();
    let cards = |addresses: &[Ipv4Addr]| -> Vec<Card> {
        let each = addresses.iter().map(|at| card("Wi-Fi", &at.to_string()));
        each.collect()
    };
    let cards = cards(&samples.service.addresses);
    let reading: Reading = Arc::new(move || Ok(cards.clone()));
    let lan = Lan::reading(net(), Reach::ThisComputer, reading);
    let announce = Announce::new()
        .with_service(service.kind.clone())
        .with_name(service.instance.clone())
        .with_port(service.port)
        .with_txt(service.txt.clone());
    lan.announce(PHONES, announce.clone()).await.unwrap();
    let port = lan.lock()[PHONES].port;
    lan.announce(PHONES, announce.clone()).await.unwrap();
    assert_eq!(lan.lock()[PHONES].port, port, "it was announced again");
    let service = Service {
        host: format!("{}.local", service.instance),
        ..service
    };
    let phone = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let ask = unhex(&samples.queries[0].query);
    let query = read_query(&ask).unwrap();
    let wanted = service.reply(&query.questions, &samples.service.addresses);
    let wanted = wanted.unwrap().with_ttl(10).bytes(Some(&query));
    phone
        .send_to(b"nonsense", ("127.0.0.1", port))
        .await
        .unwrap();
    let mut packet = [0; 2000];
    let until = Instant::now() + LONG;
    loop {
        phone.send_to(&ask, ("127.0.0.1", port)).await.unwrap();
        let answered = timeout(Duration::from_millis(500), phone.recv(&mut packet)).await;
        if answered.is_ok_and(|length| length.is_ok_and(|length| packet[..length] == wanted)) {
            break;
        }
        assert!(Instant::now() < until, "no answer");
    }
    let mut answers = 0;
    for _ in 0..200 {
        phone.send_to(&ask, ("127.0.0.1", port)).await.unwrap();
    }
    while timeout(Duration::from_millis(150), phone.recv(&mut packet))
        .await
        .is_ok_and(|length| length.is_ok())
    {
        answers += 1;
    }
    assert!((1..60).contains(&answers), "{answers}");
    lan.quiet(PHONES).await;
    assert!(!lan.is_announcing(PHONES));
    drop(UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).await.unwrap());
    lan.announce(PHONES, announce).await.unwrap();
    let port = lan.lock()[PHONES].port;
    lan.release(PHONES);
    let until = Instant::now() + LONG;
    while UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).await.is_err() {
        assert!(Instant::now() < until, "the port is still held");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn only_a_well_formed_service_is_announced() {
    let lan = Lan::reading(net(), Reach::ThisComputer, Arc::new(|| Ok(Vec::new())));
    let good = Announce::new()
        .with_service("_fuyu-remote._tcp".into())
        .with_name("desk".into())
        .with_port(1)
        .with_txt(vec!["v=1".into()]);
    let change = |change: fn(&mut Announce)| {
        let mut odd = good.clone();
        change(&mut odd);
        odd
    };
    for odd in [
        change(|one| one.service = "fuyu._tcp".into()),
        change(|one| one.service = "_fuyu._tcp.local".into()),
        change(|one| one.service = "_a-name-too-long-for-this._tcp".into()),
        change(|one| one.name = "a.b".into()),
        change(|one| one.name = String::new()),
        change(|one| one.name = "a".repeat(64)),
        change(|one| one.port = 0),
        change(|one| one.txt = vec!["x".repeat(256)]),
        change(|one| one.txt = vec![String::new(); 17]),
    ] {
        let refused = lan.announce(PHONES, odd.clone()).await.unwrap_err();
        assert_eq!(refused.code, Failure::BAD_PARAMS, "{odd:?}");
    }
    assert!(!lan.is_announcing(PHONES));
}

#[tokio::test]
async fn this_computer_is_told_at_once() {
    let reading: Reading = Arc::new(|| Ok(vec![card("Wi-Fi", "192.168.1.5")]));
    let service = LanService(Lan::reading(net(), Reach::ThisComputer, reading));
    let heard = Heard::default();
    let mut flow = service.here(heard.out());
    let until = Instant::now() + LONG;
    let mut told = Vec::new();
    while told.is_empty() {
        assert!(begin(&mut flow).is_pending());
        told = heard.take();
        assert!(Instant::now() < until, "nothing told");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["cards"][0]["address"], "192.168.1.5");
    assert_eq!(told[0]["host"], host());
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_cards_of_this_computer_can_be_read() {
    let cards = read_cards().unwrap();
    let own = cards.iter().find(|card| card.address == "127.0.0.1");
    let own = own.expect("no loopback card");
    assert!(own.internal);
    assert_eq!(own.netmask, "255.0.0.0");
    assert!(!host().is_empty());
    for card in cards {
        assert!(card.address.parse::<Ipv4Addr>().is_ok());
        assert!(
            card.mac.is_empty() || card.mac.len() >= 17,
            "{}",
            card.mac.len()
        );
    }
}

#[test]
fn responses_and_browse_targets_are_parsed_and_bad_ones_are_refused() {
    let (samples, _) = samples();
    let announced = unhex(&samples.announced);
    assert_eq!(read_response(&unhex(&samples.queries[0].query)), None);
    for length in 0..16 {
        assert_eq!(read_response(&announced[..length]), None);
    }
    let records = read_response(&announced).expect("valid announcement");
    assert!(records.iter().any(|r| matches!(&r.data, IncomingData::Ptr(_)) && r.ttl > 0));
    assert!(records.iter().any(|r| matches!(&r.data, IncomingData::Srv { port, .. } if *port == samples.service.port)));
    let addrs = records
        .iter()
        .filter(|r| matches!(&r.data, IncomingData::Addr(_)))
        .count();
    assert_eq!(addrs, samples.service.addresses.len());

    let goodbye = read_response(&unhex(&samples.goodbye)).expect("valid goodbye");
    assert!(goodbye.iter().all(|r| r.ttl == 0));

    for valid in [
        "_hap._tcp",
        "_hap._tcp.local",
        "_hap._tcp.local.",
        "_home-assistant._tcp",
        "_light._sub._hap._tcp",
        "_I1234._sub._matterc._udp.local.",
    ] {
        assert!(BrowseTarget::parse(valid).is_some(), "{valid}");
    }
    for invalid in [
        "",
        "hap._tcp",
        "_hap",
        "_hap._http",
        "_hap._tcp.evil.com",
        "_-bad._tcp",
        "_bad-._udp",
        "_a b._tcp",
    ] {
        assert!(BrowseTarget::parse(invalid).is_none(), "{invalid}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn discovered_finds_updates_and_says_goodbye_and_cleans_up_socket() {
    let reading: Reading = Arc::new(|| {
        Ok(vec![
            card("Wi-Fi", "192.168.1.5"),
            card("Ethernet", "10.0.0.7"),
        ])
    });
    let lan = Lan::reading(net(), Reach::ThisComputer, reading);
    let service = LanService(lan.clone());
    let caller = Caller::of(&Arc::from(PHONES));

    let bad = service
        .discovered(&caller, Browse::new("not-a-service"), Heard::default().out())
        .await
        .unwrap_err();
    assert_eq!(bad.code, Failure::BAD_PARAMS);

    let lamp = Announce::new()
        .with_service("_hap._tcp".into())
        .with_name("desk-lamp".into())
        .with_port(8123)
        .with_txt(vec!["id=1".into(), "room=study".into()]);
    lan.announce("@fuyu/lamp", lamp.clone()).await.unwrap();

    let heard = Heard::default();
    let flow = service.discovered(&caller, Browse::new("_hap._tcp"), heard.out());
    let task = tokio::spawn(flow);

    let next_found = || async {
        let until = Instant::now() + LONG;
        loop {
            let items = heard.take();
            if let Some(first) = items.into_iter().next() {
                return serde_json::from_value::<Found>(first).unwrap();
            }
            assert!(Instant::now() < until, "timed out waiting for Found");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };

    let first = next_found().await;
    assert_eq!(first.name, "desk-lamp");
    assert_eq!(first.host, "desk-lamp.local");
    assert_eq!(first.addresses, vec!["10.0.0.7", "192.168.1.5"]);
    assert_eq!(first.port, 8123);
    assert_eq!(first.txt, vec!["id=1", "room=study"]);
    assert!(!first.gone);

    let browse_port = lan
        .inner
        .browsing
        .lock()
        .unwrap()
        .first()
        .map(|b| b.port)
        .expect("browser registered");

    let updated = Announce::new()
        .with_service("_hap._tcp".into())
        .with_name("desk-lamp".into())
        .with_port(8124)
        .with_txt(vec!["id=1".into(), "room=bedroom".into()]);
    lan.announce("@fuyu/lamp", updated).await.unwrap();

    let mut seen_updated = false;
    let until = Instant::now() + LONG;
    while !seen_updated {
        for raw in heard.take() {
            let item: Found = serde_json::from_value(raw).unwrap();
            if !item.gone && item.port == 8124 && item.txt == vec!["id=1", "room=bedroom"] {
                seen_updated = true;
            }
        }
        assert!(Instant::now() < until, "did not receive updated Found");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    lan.quiet("@fuyu/lamp").await;
    let departed = next_found().await;
    assert_eq!(departed.name, "desk-lamp");
    assert!(departed.gone);

    task.abort();
    let _ = task.await;
    let until = Instant::now() + LONG;
    while !lan.inner.browsing.lock().unwrap().is_empty()
        || UdpSocket::bind((Ipv4Addr::LOCALHOST, browse_port)).await.is_err()
    {
        assert!(Instant::now() < until, "browser socket was not released");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn announcer_sends_one_complete_initial_announcement_without_racing() {
    let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let recv_port = receiver.local_addr().unwrap().port();
    let addr = Ipv4Addr::new(192, 168, 1, 5);
    let announcer = Announcer {
        socket: open(Reach::ThisComputer).unwrap(),
        reach: Reach::ThisComputer,
        service: Service {
            kind: "_fuyu-remote._tcp".into(),
            instance: "desk".into(),
            host: "desk.local".into(),
            port: 9000,
            txt: vec!["v=1".into()],
        },
        addresses: Arc::new(move || vec![addr]),
        local_listeners: Arc::new(move || vec![recv_port]),
        changed: Arc::new(Notify::new()),
    };
    let (stop, stopped) = watch::channel(());
    let task = tokio::spawn(announcer.run(stopped));
    let mut packets = Vec::new();
    let mut buf = [0u8; 2048];
    let first_len = timeout(LONG, receiver.recv(&mut buf))
        .await
        .expect("initial announcement arrived in time")
        .expect("udp packet");
    packets.push(buf[..first_len].to_vec());
    let quiet_until = Instant::now() + Duration::from_millis(350);
    while let Some(left) = quiet_until.checked_duration_since(Instant::now()) {
        match timeout(left, receiver.recv(&mut buf)).await {
            Ok(Ok(len)) => packets.push(buf[..len].to_vec()),
            _ => break,
        }
    }
    drop(stop);
    let _ = task.await;
    assert_eq!(packets.len(), 1, "expected exactly one initial announcement");
    let records = read_response(&packets[0]).expect("valid mdns announcement");
    assert!(records.iter().any(|r| {
        matches!(r.data, IncomingData::Addr(std::net::IpAddr::V4(ip)) if ip == addr)
    }));
}

#[test]
fn windows_virtual_adapters_are_excluded_and_each_interface_announces_its_own_address() {
    let cards = [
        card("VMware Network Adapter VMnet8", "192.168.233.1"),
        card("VirtualBox Host-Only Network", "192.168.56.1"),
        card("vEthernet (WSL (Hyper-V firewall))", "172.24.16.1"),
        card("Wi-Fi", "192.168.1.5"),
        card("Ethernet", "10.0.0.7"),
    ];
    let told = cards::told_on(&cards);
    assert_eq!(
        told,
        vec![Ipv4Addr::new(192, 168, 1, 5), Ipv4Addr::new(10, 0, 0, 7)]
    );

    let service = Service {
        kind: "_fuyu-remote._tcp".into(),
        instance: "desk".into(),
        host: "desk.local".into(),
        port: 9000,
        txt: vec!["v=1".into()],
    };
    let each = announce::per_card_whole(&service, &told, None);
    assert_eq!(each.len(), 2);
    for (addr, reply) in each {
        let records = read_response(&reply.bytes(None)).unwrap();
        let ips: Vec<_> = records
            .iter()
            .filter_map(|r| match r.data {
                IncomingData::Addr(std::net::IpAddr::V4(ip)) => Some(ip),
                _ => None,
            })
            .collect();
        assert_eq!(ips, vec![addr]);
    }

    let questions = vec![Question {
        name: "_fuyu-remote._tcp.local".into(),
        kind: PTR,
    }];
    let replies = announce::per_card_replies(&service, &questions, &told);
    assert_eq!(replies.len(), 2);
    for (addr, reply) in replies {
        let records = read_response(&reply.bytes(None)).unwrap();
        let ips: Vec<_> = records
            .iter()
            .filter_map(|r| match r.data {
                IncomingData::Addr(std::net::IpAddr::V4(ip)) => Some(ip),
                _ => None,
            })
            .collect();
        assert_eq!(ips, vec![addr]);
    }

    assert_eq!(
        announce::reply_for(std::net::IpAddr::V4(Ipv4Addr::new(192, 168, 1, 99)), &told),
        &[Ipv4Addr::new(192, 168, 1, 5)]
    );

    assert!(cards::keep_windows_card(
        false,
        false,
        "Tailscale",
        "Tailscale Tunnel",
        Ipv4Addr::new(100, 101, 2, 3),
    ));
    assert!(!cards::keep_windows_card(
        false,
        false,
        "WireGuard",
        "WireGuard Tunnel",
        Ipv4Addr::new(10, 8, 0, 2),
    ));
    assert!(!cards::keep_windows_card(
        false,
        true,
        "VMware Network Adapter VMnet8",
        "VMware Virtual Ethernet Adapter",
        Ipv4Addr::new(192, 168, 233, 1),
    ));
    let with_tailscale = [
        card("Tailscale", "100.101.2.3"),
        card("Wi-Fi", "192.168.1.5"),
    ];
    assert_eq!(
        cards::told_on(&with_tailscale),
        vec![Ipv4Addr::new(192, 168, 1, 5)]
    );

    let mut table = browse::Table::new(BrowseTarget::parse("_fuyu-remote._tcp").unwrap());
    let heard = Heard::default();
    let out = heard.out();
    let t0 = Instant::now();
    let per_card = announce::per_card_whole(&service, &told, None);
    let pkt_wifi = read_response(&per_card[0].1.bytes(None)).unwrap();
    let pkt_eth = read_response(&per_card[1].1.bytes(None)).unwrap();

    table.ingest(&pkt_wifi, t0, &out).unwrap();
    table
        .ingest(&pkt_eth, t0 + Duration::from_millis(5), &out)
        .unwrap();
    let initial_events: Vec<Found> = heard
        .take()
        .into_iter()
        .map(|raw| serde_json::from_value(raw).unwrap())
        .collect();
    assert_eq!(
        initial_events.last().unwrap().addresses,
        vec!["10.0.0.7", "192.168.1.5"]
    );

    let t30 = t0 + Duration::from_secs(30);
    table.ingest(&pkt_wifi, t30, &out).unwrap();
    table
        .ingest(&pkt_eth, t30 + Duration::from_millis(5), &out)
        .unwrap();
    assert!(
        heard.take().is_empty(),
        "per-interface cache-flush re-announcement must not flip addresses"
    );

    let t60 = t0 + Duration::from_secs(60);
    table.ingest(&pkt_wifi, t60, &out).unwrap();
    assert!(heard.take().is_empty());
    table
        .reconcile(t60 + Duration::from_millis(1_100), &out)
        .unwrap();
    let expired: Vec<Found> = heard
        .take()
        .into_iter()
        .map(|raw| serde_json::from_value(raw).unwrap())
        .collect();
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].addresses, vec!["192.168.1.5"]);
}
