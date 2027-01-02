use std::{
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

use super::*;

const SCRIPT: &str = r#"function FindProxyForURL(url, host) {
    if (shExpMatch(host, "*.example.com")) return "PROXY 10.1.2.3:8080; SOCKS 10.1.2.4:1080; DIRECT";
    if (host === "unsupported.test") return "HTTPS 10.1.2.5:443";
    return "DIRECT";
}"#;

fn serve_pac(mut socket: TcpStream, delay: Duration) {
    let _ = socket.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    while !request.windows(4).any(|window| window == b"\r\n\r\n") {
        match socket.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(read) => {
                request.extend_from_slice(&buffer[..read]);
                if request.first() == Some(&0x16) {
                    return;
                }
            }
        }
    }
    if !delay.is_zero() {
        thread::sleep(delay);
    }
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/x-ns-proxy-autoconfig\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{SCRIPT}",
        SCRIPT.len()
    );
    let _ = socket.write_all(response.as_bytes());
    let _ = socket.shutdown(Shutdown::Write);
    let _ = socket.read(&mut buffer);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
    fn CFNumberCreate(allocator: CfType, kind: CfIndex, value: *const c_void) -> CfType;
    fn CFArrayCreate(
        allocator: CfType,
        values: *const CfType,
        count: CfIndex,
        callbacks: *const c_void,
    ) -> CfType;
    fn CFDictionaryCreate(
        allocator: CfType,
        keys: *const CfType,
        values: *const CfType,
        count: CfIndex,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CfType;
}

fn cf_num(value: i32) -> Owned {
    owned(unsafe {
        CFNumberCreate(
            std::ptr::null(),
            NUMBER_SINT32,
            (&raw const value).cast::<c_void>(),
        )
    })
    .expect("cf number")
}

fn cf_array(items: &[Owned]) -> Owned {
    let raw: Vec<CfType> = items.iter().map(|item| item.0).collect();
    owned(unsafe {
        CFArrayCreate(
            std::ptr::null(),
            raw.as_ptr(),
            raw.len() as CfIndex,
            &raw const kCFTypeArrayCallBacks,
        )
    })
    .expect("cf array")
}

fn cf_dict(entries: &[(&str, Owned)]) -> Owned {
    let keys: Vec<Owned> = entries
        .iter()
        .map(|(key, _)| cf_string(key).expect("key"))
        .collect();
    let raw_keys: Vec<CfType> = keys.iter().map(|item| item.0).collect();
    let raw_values: Vec<CfType> = entries.iter().map(|(_, value)| value.0).collect();
    owned(unsafe {
        CFDictionaryCreate(
            std::ptr::null(),
            raw_keys.as_ptr(),
            raw_values.as_ptr(),
            entries.len() as CfIndex,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    })
    .expect("cf dict")
}

#[test]
fn parses_dynamic_store_proxy_dictionary_and_watches_network_changes() {
    let exceptions = cf_array(&[
        cf_string("*.local").unwrap(),
        cf_string("169.254/16").unwrap(),
    ]);
    let dict = cf_dict(&[
        ("ExcludeSimpleHostnames", cf_num(1)),
        ("ExceptionsList", exceptions),
        ("HTTPEnable", cf_num(1)),
        ("HTTPPort", cf_num(7890)),
        ("HTTPProxy", cf_string("127.0.0.1").unwrap()),
        ("HTTPSEnable", cf_num(1)),
        ("HTTPSPort", cf_num(7891)),
        ("HTTPSProxy", cf_string("fd00::1").unwrap()),
        ("ProxyAutoConfigEnable", cf_num(1)),
        (
            "ProxyAutoConfigURLString",
            cf_string("http://pac.corp.example/proxy.pac").unwrap(),
        ),
        ("ProxyAutoDiscoveryEnable", cf_num(1)),
    ]);
    let os = parse_dict(dict.0);
    assert_eq!(
        os.server.as_deref(),
        Some("http=http://127.0.0.1:7890;https=http://[fd00::1]:7891")
    );
    assert_eq!(os.bypass.as_deref(), Some("*.local,169.254/16,<local>"));
    assert_eq!(
        os.script.as_deref(),
        Some("http://pac.corp.example/proxy.pac")
    );
    assert!(os.auto_detect);

    let socks = cf_dict(&[
        ("HTTPEnable", cf_num(1)),
        ("HTTPPort", cf_num(0)),
        ("HTTPProxy", cf_string("127.0.0.1").unwrap()),
        ("SOCKSEnable", cf_num(1)),
        ("SOCKSPort", cf_num(1080)),
        ("SOCKSProxy", cf_string("127.0.0.1").unwrap()),
        ("ProxyAutoConfigEnable", cf_num(0)),
        (
            "ProxyAutoConfigURLString",
            cf_string("http://ignored/x.pac").unwrap(),
        ),
    ]);
    let os = parse_dict(socks.0);
    assert_eq!(os.server.as_deref(), Some("socks=socks5h://127.0.0.1:1080"));
    assert_eq!(os.bypass, None);
    assert_eq!(os.script, None);
    assert!(!os.auto_detect);

    let _ = detect();
    let watched = watch(Arc::new(|| {})).expect("nw_path_monitor watch");
    drop(watched);
}

#[test]
fn evaluates_a_local_pac_script_with_cfnetwork() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind pac server");
    let port = listener.local_addr().expect("addr").port();
    thread::spawn(move || {
        for socket in listener.incoming().flatten() {
            thread::spawn(move || serve_pac(socket, Duration::ZERO));
        }
    });
    let source = PacSource::Script(format!("http://127.0.0.1:{port}/proxy.pac"));
    assert_eq!(
        evaluate(&source, "https://imap.example.com:993/").as_deref(),
        Some("PROXY 10.1.2.3:8080; SOCKS 10.1.2.4:1080; DIRECT")
    );
    assert_eq!(
        evaluate(&source, "https://other.test/").as_deref(),
        Some("DIRECT")
    );
    assert_eq!(
        evaluate(&source, "https://unsupported.test/").as_deref(),
        Some("DIRECT")
    );
    let closed = TcpListener::bind("127.0.0.1:0").expect("ephemeral");
    let dead_port = closed.local_addr().expect("addr").port();
    drop(closed);
    let missing = PacSource::Script(format!("http://127.0.0.1:{dead_port}/none.pac"));
    assert_eq!(evaluate(&missing, "https://imap.example.com:993/"), None);
}

#[test]
fn slow_pac_timeout_returns_none_and_releases_context_when_reply_arrives_late() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind slow pac server");
    let port = listener.local_addr().expect("addr").port();
    thread::spawn(move || {
        for socket in listener.incoming().flatten() {
            thread::spawn(move || serve_pac(socket, Duration::from_millis(350)));
        }
    });
    let url = format!("http://127.0.0.1:{port}/slow-timeout.pac");
    let started = Instant::now();
    let (answer, weak) = evaluate_within(&url, "https://imap.example.com:993/", Duration::from_millis(100));
    assert_eq!(answer, None);
    assert!(started.elapsed() < Duration::from_secs(2));
    let wait = Instant::now();
    while weak.upgrade().is_some() && wait.elapsed() < Duration::from_secs(10) {
        thread::sleep(Duration::from_millis(20));
    }
    assert!(weak.upgrade().is_none(), "CFNetwork never released PAC context");
}
