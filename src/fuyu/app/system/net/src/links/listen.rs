use std::{
    collections::HashMap,
    convert::Infallible,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use app_system_base::Error;
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_base::Failure;
use fuyu_system_net::links::{Happened, codes};
use http_body_util::Full;
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header::{
        CACHE_CONTROL, CONNECTION, CONTENT_TYPE, HeaderName, SEC_WEBSOCKET_ACCEPT,
        SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, UPGRADE,
    },
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
    time::{Instant, sleep, timeout},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{handshake::derive_accept_key, protocol::Role},
};

use super::{
    book::{Book, Way},
    talk::{Manner, Talk, config},
};

const UNOPENED: usize = 64;
const OPENS_WITHIN: Duration = Duration::from_secs(5);
const HEADERS_AT_MOST: usize = 16 * 1024;
const FROM_ONE: usize = 6;
const VISITS: f64 = 20.0;
const VISITS_BACK: f64 = 2.0;
const HEALTH: &str = "/healthz";

type Page = Response<Full<Bytes>>;

#[derive(Default)]
struct Visits(HashMap<IpAddr, (f64, Instant)>);

impl Visits {
    fn may(&mut self, from: IpAddr) -> bool {
        let now = Instant::now();
        let left = |(had, at): &(f64, Instant)| {
            (had + now.duration_since(*at).as_secs_f64() * VISITS_BACK).min(VISITS)
        };
        self.0.retain(|_, visits| left(visits) < VISITS);
        let left = self.0.get(&from).map_or(VISITS, left);
        let may = left >= 1.0;
        self.0
            .insert(from, (if may { left - 1.0 } else { left }, now));
        may
    }
}

pub struct Rules {
    pub owner: String,
    pub path: String,
    pub health: String,
    pub most: usize,
    pub max_bytes: usize,
    pub hold: Duration,
    pub ping: Duration,
}

pub async fn bind(host: Ipv4Addr, port: u16) -> Result<(TcpListener, u16), Failure> {
    let failed = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => {
            Failure::new(codes::TAKEN, format!("port {port} is taken: {error}"))
        }
        _ => Error::failed(format!("port {port} could not be opened: {error}")).into(),
    };
    let listener = TcpListener::bind(SocketAddr::from((host, port)))
        .await
        .map_err(failed)?;
    let port = listener.local_addr().map_err(failed)?.port();
    Ok((listener, port))
}

pub fn is_path(path: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_graphic() && byte != b'?' && byte != b'#';
    path.starts_with('/') && path.len() <= 256 && path.bytes().all(plain) && path != HEALTH
}

pub async fn serve(
    listener: TcpListener,
    book: Arc<Book>,
    rules: Rules,
    mut stopped: watch::Receiver<()>,
) {
    let rules = Arc::new(rules);
    let mut visits = Visits::default();
    let mut opening = JoinSet::new();
    loop {
        tokio::select! {
            _ = stopped.changed() => return,
            Some(_) = opening.join_next() => {}
            accepted = listener.accept() => {
                let Ok((stream, from)) = accepted else {
                    sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let from = from.ip().to_canonical();
                if opening.len() < UNOPENED && visits.may(from) {
                    let door = Door {
                        book: Arc::clone(&book),
                        rules: Arc::clone(&rules),
                        from,
                        stopped: stopped.clone(),
                    };
                    opening.spawn(open(stream, door));
                }
            }
        }
    }
}

struct Door {
    book: Arc<Book>,
    rules: Arc<Rules>,
    from: IpAddr,
    stopped: watch::Receiver<()>,
}

async fn open(stream: TcpStream, door: Door) {
    let _ = stream.set_nodelay(true);
    let service = service_fn(move |request| {
        let answer = door.answer(request);
        async move { Ok::<_, Infallible>(answer) }
    });
    let connection = http1::Builder::new()
        .keep_alive(false)
        .timer(TokioTimer::new())
        .header_read_timeout(OPENS_WITHIN)
        .max_buf_size(HEADERS_AT_MOST)
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades();
    let _ = timeout(OPENS_WITHIN, connection).await;
}

fn page(status: StatusCode, body: &str) -> Page {
    let mut page = Response::new(Full::new(Bytes::from(body.to_owned())));
    *page.status_mut() = status;
    let headers = page.headers_mut();
    headers.insert(CONTENT_TYPE, "application/json".parse().expect("plain"));
    headers.insert(CACHE_CONTROL, "no-store".parse().expect("plain"));
    page
}

fn said<'a>(request: &'a Request<Incoming>, name: &HeaderName) -> &'a str {
    let value = request.headers().get(name);
    value.and_then(|value| value.to_str().ok()).unwrap_or("")
}

fn accept_key(request: &Request<Incoming>) -> Option<String> {
    let key = said(request, &SEC_WEBSOCKET_KEY);
    let whole = STANDARD.decode(key).is_ok_and(|bytes| bytes.len() == 16);
    let asked = request.method() == Method::GET
        && said(request, &UPGRADE).eq_ignore_ascii_case("websocket")
        && said(request, &SEC_WEBSOCKET_VERSION) == "13";
    (asked && whole).then(|| derive_accept_key(key.as_bytes()))
}

impl Door {
    fn answer(&self, mut request: Request<Incoming>) -> Page {
        let rules = &self.rules;
        let path = request.uri().path();
        if !request.headers().contains_key(UPGRADE) {
            let asked = path == HEALTH && !rules.health.is_empty();
            return if asked {
                page(StatusCode::OK, &rules.health)
            } else {
                page(StatusCode::NOT_FOUND, "{}")
            };
        }
        let full = self.book.accepted(&rules.owner) >= rules.most
            || self.book.strangers(&rules.owner, self.from) >= FROM_ONE;
        if full {
            return page(StatusCode::SERVICE_UNAVAILABLE, "{}");
        }
        if path != rules.path || request.uri().query().is_some() {
            return page(StatusCode::NOT_FOUND, "{}");
        }
        let Some(key) = accept_key(&request) else {
            return page(StatusCode::BAD_REQUEST, "{}");
        };
        let way = Way::Accepted(self.from);
        let ends = self.book.add(&rules.owner, way, Some(rules.hold));
        if self.stopped.has_changed().is_err() {
            self.book.forget(ends.id);
            return page(StatusCode::SERVICE_UNAVAILABLE, "{}");
        }
        let first = Happened::Accepted {
            link: ends.id,
            from: self.from.to_string(),
        };
        let talk = Talk {
            book: Arc::clone(&self.book),
            owner: rules.owner.clone(),
            manner: Manner {
                ping: rules.ping,
                says: String::new(),
                strange: true,
            },
            ends,
        };
        let upgrade = hyper::upgrade::on(&mut request);
        let config = config(rules.max_bytes);
        tokio::spawn(async move {
            let Ok(Ok(stream)) = timeout(OPENS_WITHIN, upgrade).await else {
                talk.book.forget(talk.ends.id);
                return;
            };
            let stream = TokioIo::new(stream);
            let stream = WebSocketStream::from_raw_socket(stream, Role::Server, Some(config)).await;
            talk.run(stream, first).await;
        });
        let mut answer = Response::new(Full::default());
        *answer.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
        let headers = answer.headers_mut();
        headers.insert(UPGRADE, "websocket".parse().expect("plain"));
        headers.insert(CONNECTION, "Upgrade".parse().expect("plain"));
        if let Ok(key) = key.parse() {
            headers.insert(SEC_WEBSOCKET_ACCEPT, key);
        }
        answer
    }
}
