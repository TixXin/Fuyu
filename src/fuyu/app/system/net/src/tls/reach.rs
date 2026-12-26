use std::{
    collections::VecDeque,
    io::ErrorKind,
    net::{IpAddr, SocketAddr, UdpSocket},
    sync::Arc,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_base::Failure;
use fuyu_system_base::Error;
use fuyu_system_net::tls::codes;
use percent_encoding::percent_decode_str;
use reqwest::Url;
use socket2::{SockRef, TcpKeepalive};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpStream, lookup_host},
    task::JoinSet,
    time::sleep,
};
use tokio_rustls::rustls::{ClientConfig, pki_types::ServerName};

use super::shake;

const NEXT_ADDRESS: Duration = Duration::from_millis(250);
const KEEPALIVE: Duration = Duration::from_secs(60);
const LONGEST_REPLY: usize = 16 * 1024;

pub trait Wire: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Wire for T {}

pub type Plain = Box<dyn Wire>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

impl Target {
    pub fn of(host: &str, port: u16) -> Result<Self, Failure> {
        let invalid = || Error::invalid("not a host that can be connected to");
        let bare = host.trim().trim_start_matches('[').trim_end_matches(']');
        if port == 0 || bare.is_empty() {
            return Err(invalid().into());
        }
        if let Ok(address) = bare.parse::<IpAddr>() {
            return Ok(Self {
                host: address.to_string(),
                port,
            });
        }
        if bare.contains(|sign: char| sign.is_whitespace() || "/\\@:?#%".contains(sign)) {
            return Err(invalid().into());
        }
        let url = Url::parse(&format!("https://{bare}/")).map_err(|_| invalid())?;
        let host = url.host_str().ok_or_else(invalid)?.to_owned();
        ServerName::try_from(host.as_str()).map_err(|_| invalid())?;
        Ok(Self { host, port })
    }

    pub fn name(&self) -> Result<ServerName<'static>, Failure> {
        ServerName::try_from(self.host.clone())
            .map_err(|_| Error::invalid("not a host name").into())
    }

    fn written(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

pub async fn open(
    target: &Target,
    via: Option<&str>,
    config: Arc<ClientConfig>,
) -> Result<Plain, Failure> {
    let Some(via) = via else {
        return Ok(Box::new(connect(&target.host, target.port).await?));
    };
    let refused = || Failure::new(codes::PROXY, "this proxy address cannot be used");
    let via = Url::parse(via).map_err(|_| refused())?;
    let host = via.host_str().ok_or_else(refused)?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let usual = match via.scheme() {
        "http" => 80,
        "https" => 443,
        "socks5" | "socks5h" => 1080,
        _ => return Err(refused()),
    };
    let through = Target::of(host, via.port().unwrap_or(usual))?;
    let decoded = |text: &str| percent_decode_str(text).collect::<Vec<u8>>();
    let account = (!via.username().is_empty() || via.password().is_some()).then(|| {
        let password = via.password().unwrap_or("");
        (decoded(via.username()), decoded(password))
    });
    let plain = connect(&through.host, through.port).await;
    let plain = plain.map_err(|failure| {
        let why = format!("cannot connect to the proxy: {}", failure.message);
        Failure::new(codes::PROXY, why)
    })?;
    match via.scheme() {
        "http" => tunnel(Box::new(plain), target, account).await,
        "https" => {
            let stream = shake(Box::new(plain), &through, config).await?;
            tunnel(Box::new(stream), target, account).await
        }
        _ => socks(Box::new(plain), target, account).await,
    }
}

async fn connect(host: &str, port: u16) -> Result<TcpStream, Failure> {
    let no_host = |why: String| {
        if is_offline() {
            Error::unreachable("this computer is offline").into()
        } else {
            Failure::new(codes::NO_HOST, why)
        }
    };
    let found: Vec<SocketAddr> = lookup_host((host, port))
        .await
        .map_err(|error| no_host(error.to_string()))?
        .collect();
    let mut waiting = in_turns(found);
    let mut trying = JoinSet::new();
    let mut last = no_host("the host has no address".to_owned());
    loop {
        if let Some(address) = waiting.pop_front() {
            trying.spawn(TcpStream::connect(address));
        }
        tokio::select! {
            done = trying.join_next() => match done {
                Some(Ok(Ok(stream))) => {
                    settle(&stream);
                    return Ok(stream);
                }
                Some(Ok(Err(error))) => last = unanswered(&error),
                Some(Err(error)) => last = Error::failed(error.to_string()).into(),
                None => return Err(last),
            },
            () = sleep(NEXT_ADDRESS), if !waiting.is_empty() => {}
        }
    }
}

fn unanswered(error: &std::io::Error) -> Failure {
    let why = error.to_string();
    match error.kind() {
        ErrorKind::ConnectionRefused => Failure::new(codes::REFUSED, why),
        ErrorKind::TimedOut => Error::timeout(why).into(),
        _ => Error::unreachable(why).into(),
    }
}

fn is_offline() -> bool {
    let leads = |from: &str, to: &str| UdpSocket::bind(from).and_then(|socket| socket.connect(to));
    leads("0.0.0.0:0", "1.1.1.1:53").is_err()
        && leads("[::]:0", "[2606:4700:4700::1111]:53").is_err()
}

fn in_turns(found: Vec<SocketAddr>) -> VecDeque<SocketAddr> {
    let first_is_v6 = found.first().is_some_and(SocketAddr::is_ipv6);
    let (mut first, mut other): (VecDeque<_>, VecDeque<_>) = found
        .into_iter()
        .partition(|address| address.is_ipv6() == first_is_v6);
    let mut turns = VecDeque::new();
    while !first.is_empty() || !other.is_empty() {
        turns.extend(first.pop_front());
        turns.extend(other.pop_front());
    }
    turns
}

fn settle(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    let alive = TcpKeepalive::new()
        .with_time(KEEPALIVE)
        .with_interval(KEEPALIVE / 4);
    let _ = SockRef::from(stream).set_tcp_keepalive(&alive);
}

type Account = Option<(Vec<u8>, Vec<u8>)>;

fn broken(error: std::io::Error) -> Failure {
    Failure::new(codes::PROXY, format!("the proxy hung up: {error}"))
}

async fn tunnel(mut plain: Plain, target: &Target, account: Account) -> Result<Plain, Failure> {
    let place = target.written();
    let mut request = format!("CONNECT {place} HTTP/1.1\r\nHost: {place}\r\n");
    if let Some((mut user, password)) = account {
        user.push(b':');
        user.extend(password);
        let user = STANDARD.encode(user);
        request.push_str(&format!("Proxy-Authorization: Basic {user}\r\n"));
    }
    request.push_str("\r\n");
    plain.write_all(request.as_bytes()).await.map_err(broken)?;
    plain.flush().await.map_err(broken)?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() == LONGEST_REPLY {
            return Err(Failure::new(codes::PROXY, "the proxy says too much"));
        }
        head.push(plain.read_u8().await.map_err(broken)?);
    }
    let head = String::from_utf8_lossy(&head);
    let status = head.split_ascii_whitespace().nth(1).unwrap_or("");
    if head.starts_with("HTTP/1.") && status.len() == 3 && status.starts_with('2') {
        Ok(plain)
    } else {
        Err(Failure::new(
            codes::PROXY,
            format!("the proxy refused with {status}"),
        ))
    }
}

async fn socks(mut plain: Plain, target: &Target, account: Account) -> Result<Plain, Failure> {
    let refused = |why: &str| Failure::new(codes::PROXY, why);
    let methods: &[u8] = if account.is_some() {
        &[5, 2, 0, 2]
    } else {
        &[5, 1, 0]
    };
    plain.write_all(methods).await.map_err(broken)?;
    plain.flush().await.map_err(broken)?;
    let mut chosen = [0; 2];
    plain.read_exact(&mut chosen).await.map_err(broken)?;
    match (chosen, account) {
        ([5, 0], _) => {}
        ([5, 2], Some((user, password))) => {
            let length = |text: &[u8]| {
                u8::try_from(text.len()).map_err(|_| refused("the proxy account is too long"))
            };
            let mut login = vec![1, length(&user)?];
            login.extend(&user);
            login.push(length(&password)?);
            login.extend(&password);
            plain.write_all(&login).await.map_err(broken)?;
            plain.flush().await.map_err(broken)?;
            let mut answer = [0; 2];
            plain.read_exact(&mut answer).await.map_err(broken)?;
            if answer[1] != 0 {
                return Err(refused("the proxy does not take this account"));
            }
        }
        _ => return Err(refused("the proxy wants something else to let us in")),
    }
    let mut request = vec![5, 1, 0];
    match target.host.parse::<IpAddr>() {
        Ok(IpAddr::V4(address)) => {
            request.push(1);
            request.extend(address.octets());
        }
        Ok(IpAddr::V6(address)) => {
            request.push(4);
            request.extend(address.octets());
        }
        Err(_) => {
            request.push(3);
            request.push(u8::try_from(target.host.len()).map_err(|_| refused("a long name"))?);
            request.extend(target.host.bytes());
        }
    }
    request.extend(target.port.to_be_bytes());
    plain.write_all(&request).await.map_err(broken)?;
    plain.flush().await.map_err(broken)?;
    let mut answer = [0; 4];
    plain.read_exact(&mut answer).await.map_err(broken)?;
    if answer[..2] != [5, 0] {
        let why = format!("the proxy could not connect: {}", answer[1]);
        return Err(refused(&why));
    }
    let left = match answer[3] {
        1 => 4,
        4 => 16,
        3 => usize::from(plain.read_u8().await.map_err(broken)?),
        _ => return Err(refused("the proxy answers something odd")),
    };
    let mut bound = vec![0; left + 2];
    plain.read_exact(&mut bound).await.map_err(broken)?;
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_host_is_taken_as_one() {
        let host = |text: &str| Target::of(text, 993).map(|target| target.host).ok();
        assert_eq!(host("IMAP.Test "), Some("imap.test".to_owned()));
        assert_eq!(host("[::1]"), Some("::1".to_owned()));
        assert_eq!(host("邮件.test"), Some("xn--5nq051n.test".to_owned()));
        for odd in ["", "a b", "a\r\nb", "a/b", "u@h", "h:25", "a%0d"] {
            assert_eq!(host(odd), None, "{odd:?}");
        }
        assert!(Target::of("a.test", 0).is_err());
        let six = Target::of("::1", 25).map(|target| target.written()).ok();
        assert_eq!(six.as_deref(), Some("[::1]:25"));
    }

    #[test]
    fn both_kinds_of_address_get_their_turn() {
        let found = ["[::1]:1", "[::2]:1", "1.1.1.1:1", "[::3]:1"];
        let found = found.iter().filter_map(|text| text.parse().ok()).collect();
        let turns: Vec<String> = in_turns(found).iter().map(ToString::to_string).collect();
        assert_eq!(turns, ["[::1]:1", "1.1.1.1:1", "[::2]:1", "[::3]:1"]);
    }
}
