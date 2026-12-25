use crate::services::Net;
use fuyu_plugin::{api::Caller, collect};
use fuyu_system_net::net::{Chunk, Part, ProxyChoice, Receive, Request};

const MAX_ANSWER: usize = 2 * 1024 * 1024;

pub struct Answer {
    pub status: u16,
    pub retry_after_ms: Option<i64>,
    pub body: String,
}

impl Answer {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

pub fn get(url: String, headers: Vec<(String, String)>, timeout_ms: u32) -> Request {
    Request {
        url,
        headers,
        receive: Receive::Text,
        connect_timeout_ms: timeout_ms,
        idle_timeout_ms: timeout_ms,
        total_timeout_ms: timeout_ms,
        no_redirect: true,
        ..Request::default()
    }
}

pub fn post(
    url: String,
    mut headers: Vec<(String, String)>,
    body: String,
    timeout_ms: u32,
) -> Request {
    headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
    Request {
        method: "POST".to_owned(),
        body: vec![Part::Text { text: body }],
        ..get(url, headers, timeout_ms)
    }
}

pub fn through(request: Request, proxy: Option<String>) -> Request {
    match proxy {
        Some(url) => Request {
            proxy: ProxyChoice::Url { url },
            ..request
        },
        None => request,
    }
}

pub async fn send(net: &dyn Net, request: Request) -> Option<Answer> {
    let (out, parts) = collect::<Chunk>();
    net.request(Caller::default(), request, out).await.ok()?;
    let mut answer = None;
    for part in parts.take().ok()? {
        match part {
            Chunk::Head {
                status, headers, ..
            } => {
                let retry = headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"));
                let retry_after_ms = retry.and_then(|(_, value)| value.trim().parse::<i64>().ok());
                let retry_after_ms = retry_after_ms
                    .filter(|seconds| *seconds >= 0)
                    .map(|seconds| seconds.min(3600) * 1000);
                answer = Some(Answer {
                    status,
                    retry_after_ms,
                    body: String::new(),
                });
            }
            Chunk::Text { text } => {
                let answer = answer.as_mut()?;
                if answer.body.len() + text.len() > MAX_ANSWER {
                    return None;
                }
                answer.body.push_str(&text);
            }
            _ => {}
        }
    }
    answer
}
