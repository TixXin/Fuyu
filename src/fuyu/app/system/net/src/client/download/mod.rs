mod partial;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, oneshot};
use bytes::Bytes;
use fuyu_system_base::Out;
use fuyu_system_net::net::{Download, MAX_MIRRORS, Progress, ProxyChoice};
use reqwest::{Method, Response, Url, header};
use tokio::{task::JoinSet, time::timeout};

use super::{CONNECT, IDLE, Inner, Net, Outgoing, SendPolicy, address_of, failure, send_http};
use partial::{Partial, Stop, disk};

impl Net {
    pub fn cancel_download(&self, owner: &str, path: &str) -> bool {
        let running = super::lock(&self.inner.running);
        let Some(task) = running
            .tasks
            .values()
            .find(|task| task.downloading(owner, path))
        else {
            return false;
        };
        !task.task.is_finished() && task.stop()
    }

    pub async fn download(&self, owner: &str, ask: Download, out: Out<Progress>) -> Result<()> {
        if owner.is_empty() || !(1..=MAX_MIRRORS).contains(&ask.urls.len()) {
            return Err(Error::invalid(
                "a plugin and one to four addresses are required",
            ));
        }
        let urls = ask
            .urls
            .iter()
            .map(|url| address_of(url))
            .collect::<Result<Vec<_>>>()?;
        if ask.sha256.len() != 64 || !ask.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::invalid("expected a SHA-256 digest"));
        }
        let limit = ask.size.checked_mul(2).ok_or_else(too_large)?;
        let (give, take) = oneshot::channel();
        let inner = Arc::clone(&self.inner);
        let who = owner.to_owned();
        let stop = Stop::default();
        let target = (ask.path.clone(), stop.flag());
        let _ticket = self.track(owner, urls.len(), Some(target), async move {
            let work = transfer(inner, who, ask, urls, limit, out, stop);
            let result = timeout(Duration::from_secs(3600), work).await;
            give.send(result.unwrap_or_else(|_| Err(Error::timeout("download took too long"))));
        })?;
        take.await
            .unwrap_or_else(|| Err(Error::gone("download cancelled")))
    }
}

async fn transfer(
    inner: Arc<Inner>,
    owner: String,
    ask: Download,
    urls: Vec<Url>,
    limit: u64,
    out: Out<Progress>,
    stop: Stop,
) -> Result<()> {
    let flag = stop.flag();
    let source = Arc::clone(&inner.sources);
    let who = owner.clone();
    let mut file = disk(move || Partial::open(source.folder(&who)?, ask, limit, flag)).await?;
    let progress = |received, total, done| {
        out.send(&Progress {
            received,
            total,
            done,
        })
        .map_err(|e| Error::failed(e.message))
    };
    if file.len == 0 || !file.verified() {
        let mut sources = JoinSet::new();
        for url in urls {
            let (inner, who, start) = (Arc::clone(&inner), owner.clone(), file.len);
            sources.spawn(async move { connect(inner, who, url, start, limit).await });
        }
        let mut winner = loop {
            let next = sources
                .join_next()
                .await
                .ok_or_else(|| Error::unreachable("no source"))?;
            match next.map_err(|e| Error::failed(e.to_string()))? {
                Ok(found) => break found,
                Err(error) if sources.is_empty() => return Err(error),
                Err(_) => {}
            }
        };
        drop(sources);
        if winner.from == 0 && file.len != 0 {
            file = disk(move || file.reset()).await?;
        }
        progress(file.len, winner.total, false)?;
        let mut last = Instant::now();
        let mut chunk = winner.first;
        while let Some(bytes) = chunk {
            let size = file
                .len
                .checked_add(bytes.len() as u64)
                .ok_or_else(too_large)?;
            if size > limit || winner.total.is_some_and(|total| size > total) {
                return Err(too_large());
            }
            file = disk(move || file.append(&bytes)).await?;
            if last.elapsed() >= Duration::from_millis(150) {
                progress(file.len, winner.total, false)?;
                last = Instant::now();
            }
            chunk = read(&mut winner.response).await?;
        }
        if winner.total.is_some_and(|total| total != file.len) {
            return Err(Error::failed("incomplete download"));
        }
        if !file.verified() {
            disk(move || file.reset()).await?;
            return Err(Error::damaged("download failed SHA-256 verification"));
        }
    }
    let size = file.len;
    disk(move || file.save()).await?;
    progress(size, Some(size), true)
}

struct Source {
    response: Response,
    from: u64,
    total: Option<u64>,
    first: Option<Bytes>,
}

async fn connect(
    inner: Arc<Inner>,
    owner: String,
    url: Url,
    mut start: u64,
    limit: u64,
) -> Result<Source> {
    loop {
        let mut headers = header::HeaderMap::new();
        headers.insert(
            header::ACCEPT_ENCODING,
            header::HeaderValue::from_static("identity"),
        );
        if start > 0 {
            let range = format!("bytes={start}-").parse().map_err(|_| bad_range())?;
            headers.insert(header::RANGE, range);
        }
        let request = Outgoing {
            url: url.clone(),
            method: Method::GET,
            headers,
            secrets: header::HeaderMap::new(),
            body: Bytes::new(),
        };
        let mut response = send_http(
            &inner,
            &owner,
            request,
            SendPolicy {
                connect: CONNECT,
                idle: IDLE,
                proxy: ProxyChoice::User,
                no_redirect: false,
                public_only: false,
            },
        )
        .await?;
        let (from, total) = match response.status().as_u16() {
            200 => (0, response.content_length()),
            206 if start > 0 => (start, Some(range_total(&response, start)?)),
            416 if start > 0 => {
                start = 0;
                continue;
            }
            code => return Err(Error::failed(format!("download returned HTTP {code}"))),
        };
        if total.is_some_and(|size| size > limit) {
            return Err(too_large());
        }
        let first = read(&mut response).await?;
        if first
            .as_ref()
            .is_some_and(|chunk| chunk.len() as u64 > limit - from)
        {
            return Err(too_large());
        }
        return Ok(Source {
            response,
            from,
            total,
            first,
        });
    }
}

fn range_total(response: &Response, start: u64) -> Result<u64> {
    let range = response
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|text| text.strip_prefix("bytes "))
        .and_then(|range| range.split_once('/'))
        .ok_or_else(bad_range)?;
    let (low, high) = range.0.split_once('-').ok_or_else(bad_range)?;
    let number = |s: &str| s.parse::<u64>().map_err(|_| bad_range());
    let total = number(range.1)?;
    if number(low)? != start
        || start >= total
        || number(high)? != total - 1
        || response
            .content_length()
            .is_some_and(|length| length != total - start)
    {
        return Err(bad_range());
    }
    Ok(total)
}

async fn read(response: &mut Response) -> Result<Option<Bytes>> {
    timeout(IDLE, response.chunk())
        .await
        .map_err(|_| Error::timeout("the download stalled"))?
        .map_err(failure)
}

fn bad_range() -> Error {
    Error::failed("invalid download range")
}

fn too_large() -> Error {
    Error::invalid("download exceeds the size limit")
}

#[cfg(test)]
mod tests;
