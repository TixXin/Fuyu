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

#[test]
fn parses_scutil_proxy_sections_and_simple_hostnames() {
    let text = "<dictionary> {\n  ExcludeSimpleHostnames : 1\n  ExceptionsList : <array> {\n    0 : *.local\n    1 : 169.254/16\n  }\n  HTTPEnable : 1\n  HTTPPort : 7890\n  HTTPProxy : 127.0.0.1\n  HTTPSEnable : 1\n  HTTPSPort : 7891\n  HTTPSProxy : fd00::1\n  ProxyAutoConfigEnable : 1\n  ProxyAutoConfigURLString : http://pac.corp.example/proxy.pac\n  ProxyAutoDiscoveryEnable : 1\n}\n";
    let os = parse(text);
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

    let socks = "<dictionary> {\n  SOCKSEnable : 1\n  SOCKSPort : 1080\n  SOCKSProxy : 127.0.0.1\n  ProxyAutoConfigEnable : 0\n  ProxyAutoConfigURLString : http://ignored/x.pac\n}\n";
    let os = parse(socks);
    assert_eq!(os.server.as_deref(), Some("socks=socks5h://127.0.0.1:1080"));
    assert_eq!(os.bypass, None);
    assert_eq!(os.script, None);
    assert!(!os.auto_detect);
}

#[test]
fn ignores_scoped_subdictionaries_and_zero_ports_in_scutil_output() {
    let scoped = "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 0\n  HTTPProxy : 127.0.0.1\n  __SCOPED__ : <dictionary> {\n    en0 : <dictionary> {\n      HTTPEnable : 1\n      HTTPPort : 8888\n      HTTPProxy : 10.0.0.1\n      ExceptionsList : <array> {\n        0 : scoped.example\n      }\n    }\n  }\n  SOCKSEnable : 1\n  SOCKSPort : 1080\n  SOCKSProxy : 127.0.0.1\n}\n";
    let os = parse(scoped);
    assert_eq!(os.server.as_deref(), Some("socks=socks5h://127.0.0.1:1080"));
    assert_eq!(os.bypass, None);

    let scoped_only = "<dictionary> {\n  __SCOPED__ : <dictionary> {\n    en0 : <dictionary> {\n      HTTPEnable : 1\n      HTTPPort : 8888\n      HTTPProxy : 10.0.0.1\n    }\n  }\n}\n";
    let os = parse(scoped_only);
    assert_eq!(os.server, None);
    assert_eq!(os.bypass, None);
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
