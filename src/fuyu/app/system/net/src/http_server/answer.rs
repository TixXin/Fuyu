use std::{
    convert::Infallible,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use app_system_base::Result;
use bytes::Bytes;
use fuyu_system_base::{Bytes as Raw, Content};
use fuyu_system_net::http_server::{
    Gone, MAX_BODY, MAX_INLINE, MAX_WAITING, Request, SERVICE, Why, event,
};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::{
    StatusCode,
    body::{Body, Incoming},
    header::{HeaderMap, HeaderName},
};
use tokio::sync::oneshot;

use super::{
    HttpServer,
    gate::{Gate, from_here},
    reply::Reply,
    state::Held,
};

const BODY_WITHIN: Duration = Duration::from_secs(30);

type Response = hyper::Response<Full<Bytes>>;

struct Route {
    owner: String,
    mount: String,
    gate: Gate,
    hold: Duration,
    fallback: Reply,
}

struct Waiting {
    server: HttpServer,
    id: u64,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.server.gave_up(self.id, Why::Away);
    }
}

pub(super) async fn answer(
    server: HttpServer,
    port: u16,
    request: hyper::Request<Incoming>,
) -> std::result::Result<Response, Infallible> {
    let reply = match take(server, port, request).await {
        Ok(reply) => reply,
        Err(status) => Reply::plain(status),
    };
    Ok(reply.into_response())
}

async fn take(
    server: HttpServer,
    port: u16,
    request: hyper::Request<Incoming>,
) -> std::result::Result<Reply, StatusCode> {
    let (head, body) = request.into_parts();
    from_here(&head.uri, &head.headers, port)?;
    let route = server
        .route(port, head.uri.path())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let checked = route
        .gate
        .check_head(&route.mount, &head)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if body.size_hint().lower() > MAX_BODY as u64 {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let body = tokio::time::timeout(BODY_WITHIN, Limited::new(body, MAX_BODY).collect())
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
        .map_err(|error| {
            if error.is::<LengthLimitError>() {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            }
        })?
        .to_bytes();
    if !checked.verify_body(&route.gate, &head, &body) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let arrived_ms = now_ms();
    let asked = Request::new()
        .with_id(0)
        .with_port(port)
        .with_mount(route.mount.clone())
        .with_method(head.method.as_str().to_owned())
        .with_path(checked.path)
        .with_query(head.uri.query().unwrap_or("").to_owned())
        .with_headers(passed_on(&head.headers, route.gate.stripped_header()))
        .with_body(None)
        .with_arrived_ms(arrived_ms)
        .with_deadline_ms(arrived_ms + route.hold.as_millis() as u64);
    let hold = route.hold;
    let fallback = route.fallback.clone();
    let (id, mut answered) = server.keep(route, asked, &body)?;
    let _waiting = Waiting {
        server: server.clone(),
        id,
    };
    Ok(match tokio::time::timeout(hold, &mut answered).await {
        Ok(reply) => reply.unwrap_or(fallback),
        Err(_) => {
            server.gave_up(id, Why::Late);
            answered.try_recv().unwrap_or(fallback)
        }
    })
}

fn passed_on(headers: &HeaderMap, stripped: Option<&HeaderName>) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, _)| stripped != Some(*name))
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        })
        .collect()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

impl HttpServer {
    fn route(&self, port: u16, path: &str) -> Option<Route> {
        let state = self.state();
        let (mount, found) = state.ports.get(&port)?.under(path)?;
        Some(Route {
            owner: found.owner.clone(),
            mount: mount.to_owned(),
            gate: found.gate.clone(),
            hold: found.hold,
            fallback: found.fallback.clone(),
        })
    }

    fn body_for(&self, owner: &str, body: &Bytes) -> Result<(Content, Option<u64>)> {
        if body.len() > MAX_INLINE {
            let id = self.inner.blobs.put(owner, body.to_vec())?;
            return Ok((Content::Blob(id), Some(id)));
        }
        Ok(match std::str::from_utf8(body) {
            Ok(text) => (Content::Text(text.to_owned()), None),
            Err(_) => (Content::Bytes(Raw(body.to_vec())), None),
        })
    }

    fn keep(
        &self,
        route: Route,
        mut request: Request,
        body: &Bytes,
    ) -> std::result::Result<(u64, oneshot::Receiver<Reply>), StatusCode> {
        let (content, blob) = self
            .body_for(&route.owner, body)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        request.body = Some(content);
        let (answer, answered) = oneshot::channel();
        let (owner, port) = (route.owner.clone(), request.port);
        let kept = {
            let mut state = self.state();
            let still = state
                .ports
                .get(&port)
                .and_then(|one| one.mounts.get(&route.mount))
                .is_some_and(|one| one.owner == route.owner && one.gate == route.gate);
            if still && state.waiting_for(&owner) < MAX_WAITING {
                state.last += 1;
                request.id = state.last;
                let held = Held {
                    owner: owner.clone(),
                    port,
                    request: request.clone(),
                    blob,
                    fallback: route.fallback,
                    answer,
                };
                state.held.insert(request.id, held);
                true
            } else {
                false
            }
        };
        if !kept {
            self.drop_body(&owner, blob);
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        self.tell(&owner, event::REQUEST, &request);
        Ok((request.id, answered))
    }

    fn gave_up(&self, id: u64, why: Why) {
        let held = self.state().held.remove(&id);
        if let Some(held) = held {
            self.drop_body(&held.owner, held.blob);
            self.tell(&held.owner, event::GONE, &Gone::new(id, why));
        }
    }

    fn tell(&self, owner: &str, name: &str, body: &impl serde::Serialize) {
        if let Ok(body) = serde_json::to_value(body) {
            self.inner.events.emit(owner, SERVICE, name, body);
        }
    }
}
