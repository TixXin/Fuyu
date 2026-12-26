use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use fuyu_plugin::{api::Caller, collect};
use fuyu_system_base::timer::Wait;
use fuyu_system_data::fs::Remove;
use fuyu_system_net::net::{Chunk, Part, Receive, Request};

use crate::{
    config::{ErrorInfo, MAX_SYNC_FILE_BYTES},
    layout::META_FILE,
    services::{Fs, Net, Pace, Timer},
    store::write_bytes_atomic,
    transport::{Listed, TransportError, is_ignored_name, is_safe_path},
    webdav_proto::{
        DavEntry, EtagToken, ParsedUrl, RateBudget, decoded_segments, extract_href_path,
        normalize_webdav_url, parse_multistatus, percent_encode_segment,
    },
};

const MAX_REDIRECTS: usize = 5;
const MAX_BACKOFF_RETRIES: u32 = 2;
const MAX_INLINE_BACKOFF_MS: u64 = 3_000;
const PAGINATE_PAGE_SIZE: usize = 500;
const MAX_PAGINATE_PAGES: usize = 20;
const MAX_INLINE_PUT_BYTES: usize = 3 * 1024 * 1024;
const WEBDAV_STAGING_FILE: &str = "sync-state/.webdav-put-staging.bin";

const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/><d:getetag/></d:prop></d:propfind>"#;

fn parse_retry_after_ms(headers: &[(String, String)]) -> Option<u64> {
    let val = header_val(headers, "retry-after")?;
    let secs: u64 = val.trim().parse().ok()?;
    Some(secs.saturating_mul(1_000))
}

fn header_val<'a>(headers: &'a [(String, String)], wanted: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
        .map(|(_, val)| val.as_str())
}

struct RawReply {
    final_url: ParsedUrl,
    status: u16,
    etag: Option<EtagToken>,
    paginate_total: Option<usize>,
    bytes: Vec<u8>,
}

pub struct WebdavTransport {
    net: Arc<dyn Net>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    base_url: ParsedUrl,
    auth_header: String,
    password: String,
    now_ms: u64,
    pub budget: RateBudget,
    known_dirs: BTreeSet<String>,
    etags: BTreeMap<String, EtagToken>,
}

impl WebdavTransport {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        net: Arc<dyn Net>,
        fs: Arc<dyn Fs>,
        timer: Arc<dyn Timer>,
        raw_url: &str,
        username: &str,
        password: &str,
        now_ms: u64,
        budget: RateBudget,
    ) -> Result<Self, ErrorInfo> {
        let base_url = normalize_webdav_url(raw_url)?;
        let user = username.trim();
        if user.is_empty() {
            return Err(ErrorInfo::WebdavNeedUser);
        }
        if password.is_empty() {
            return Err(ErrorInfo::WebdavNeedPass);
        }
        let creds = format!("{user}:{password}");
        let auth_header = format!("Basic {}", BASE64.encode(creds.as_bytes()));
        Ok(Self {
            net,
            fs,
            timer,
            base_url,
            auth_header,
            password: password.to_owned(),
            now_ms,
            budget,
            known_dirs: BTreeSet::new(),
            etags: BTreeMap::new(),
        })
    }

    fn redact(&self, text: &str) -> String {
        if self.password.is_empty() {
            text.to_owned()
        } else {
            text.replace(&self.password, "[REDACTED]")
        }
    }

    fn resolve_url(&self, rel_path: &str, as_dir: bool) -> Result<ParsedUrl, TransportError> {
        if !is_safe_path(rel_path) {
            return Err(TransportError::Failed(ErrorInfo::IoFailed {
                why: format!("invalid sync path: {rel_path}"),
            }));
        }
        let mut path = self.base_url.path.clone();
        if !path.ends_with('/') {
            path.push('/');
        }
        for (idx, part) in rel_path.split('/').enumerate() {
            if idx > 0 {
                path.push('/');
            }
            path.push_str(&percent_encode_segment(part));
        }
        if as_dir && !path.ends_with('/') {
            path.push('/');
        }
        Ok(ParsedUrl {
            scheme: self.base_url.scheme.clone(),
            host: self.base_url.host.clone(),
            port: self.base_url.port,
            path,
        })
    }

    async fn send_once(
        &mut self,
        method: &str,
        url: &ParsedUrl,
        extra_headers: &[(&str, String)],
        body: Option<&[u8]>,
        pace: &mut Pace,
    ) -> Result<(u16, Vec<(String, String)>, Vec<u8>), TransportError> {
        if self.budget.acquire(self.now_ms).is_err() {
            return Err(TransportError::Unavailable(ErrorInfo::WebdavRateLimited));
        }
        let mut headers = vec![
            ("Authorization".into(), self.auth_header.clone()),
            ("Accept-Encoding".into(), "identity".into()),
            ("User-Agent".into(), "Fuyu-Sync/0.1".into()),
        ];
        for (name, value) in extra_headers {
            headers.push(((*name).to_owned(), value.clone()));
        }
        let mut staged = false;
        let parts = match body {
            None => Vec::new(),
            Some(bytes) if bytes.len() <= MAX_INLINE_PUT_BYTES => match std::str::from_utf8(bytes)
            {
                Ok(text) => vec![Part::Text {
                    text: text.to_owned(),
                }],
                Err(_) => {
                    write_bytes_atomic(&*self.fs, WEBDAV_STAGING_FILE, bytes, Some(pace))
                        .await
                        .map_err(|e| {
                            TransportError::Failed(ErrorInfo::IoFailed { why: e.message })
                        })?;
                    staged = true;
                    vec![Part::File {
                        path: WEBDAV_STAGING_FILE.into(),
                        offset: 0,
                        length: None,
                        base64: false,
                    }]
                }
            },
            Some(bytes) => {
                write_bytes_atomic(&*self.fs, WEBDAV_STAGING_FILE, bytes, Some(pace))
                    .await
                    .map_err(|e| TransportError::Failed(ErrorInfo::IoFailed { why: e.message }))?;
                staged = true;
                vec![Part::File {
                    path: WEBDAV_STAGING_FILE.into(),
                    offset: 0,
                    length: None,
                    base64: false,
                }]
            }
        };
        let req = Request {
            method: method.to_owned(),
            url: url.to_url_string(),
            headers,
            body: parts,
            receive: Receive::Base64,
            connect_timeout_ms: 10_000,
            idle_timeout_ms: 20_000,
            total_timeout_ms: 30_000,
            no_redirect: true,
            ..Request::default()
        };
        let (out, heard) = collect::<Chunk>();
        let call_res = self.net.request(Caller::default(), req, out).await;
        if staged {
            let _ = self
                .fs
                .remove(
                    Caller::default(),
                    Remove {
                        path: WEBDAV_STAGING_FILE.into(),
                        recursive: false,
                        permanent: true,
                    },
                )
                .await;
        }
        if let Err(failure) = call_res {
            return Err(TransportError::Unavailable(ErrorInfo::WebdavOffline {
                why: self.redact(&failure.message),
            }));
        }
        let chunks = heard.take().map_err(|failure| {
            TransportError::Unavailable(ErrorInfo::WebdavOffline {
                why: self.redact(&failure.message),
            })
        })?;
        let mut status = 0u16;
        let mut resp_headers = Vec::new();
        let mut out_bytes = Vec::new();
        for chunk in chunks {
            match chunk {
                Chunk::Head {
                    status: s, headers, ..
                } => {
                    status = s;
                    resp_headers = headers;
                }
                Chunk::Text { text } => {
                    if (out_bytes.len() + text.len()) as u64 > MAX_SYNC_FILE_BYTES {
                        return Err(TransportError::Failed(ErrorInfo::FileTooLarge {
                            path: url.path.clone(),
                        }));
                    }
                    pace.spend(text.len()).await;
                    out_bytes.extend_from_slice(text.as_bytes());
                }
                Chunk::Line { line } => {
                    if (out_bytes.len() + line.len() + 1) as u64 > MAX_SYNC_FILE_BYTES {
                        return Err(TransportError::Failed(ErrorInfo::FileTooLarge {
                            path: url.path.clone(),
                        }));
                    }
                    pace.spend(line.len()).await;
                    out_bytes.extend_from_slice(line.as_bytes());
                    out_bytes.push(b'\n');
                }
                Chunk::Bytes { data } => {
                    let decoded = BASE64.decode(data.as_bytes()).map_err(|_| {
                        TransportError::Failed(ErrorInfo::IoFailed {
                            why: "invalid base64 chunk from net/v1".into(),
                        })
                    })?;
                    if (out_bytes.len() + decoded.len()) as u64 > MAX_SYNC_FILE_BYTES {
                        return Err(TransportError::Failed(ErrorInfo::FileTooLarge {
                            path: url.path.clone(),
                        }));
                    }
                    pace.spend(decoded.len()).await;
                    out_bytes.extend_from_slice(&decoded);
                }
                Chunk::End { .. } => {}
            }
        }
        Ok((status, resp_headers, out_bytes))
    }

    async fn request(
        &mut self,
        method: &str,
        initial_url: &ParsedUrl,
        extra_headers: &[(&str, String)],
        body: Option<&[u8]>,
        pace: &mut Pace,
    ) -> Result<RawReply, TransportError> {
        let mut current = initial_url.clone();
        let mut hops = 0usize;
        loop {
            let mut attempt = 0u32;
            let (status, headers, bytes) = loop {
                let (status, headers, bytes) = self
                    .send_once(method, &current, extra_headers, body, pace)
                    .await?;
                if matches!(status, 429 | 503) {
                    let retry_ms = parse_retry_after_ms(&headers);
                    let wait_ms = RateBudget::compute_backoff_ms(retry_ms, attempt);
                    if attempt < MAX_BACKOFF_RETRIES && wait_ms <= MAX_INLINE_BACKOFF_MS {
                        attempt += 1;
                        let _ = self
                            .timer
                            .wait(Caller::default(), Wait { millis: wait_ms })
                            .await;
                        self.now_ms = self.now_ms.saturating_add(wait_ms);
                        continue;
                    }
                    let cooldown = retry_ms.unwrap_or(30_000);
                    self.budget.set_cooldown(self.now_ms, cooldown);
                    return Err(TransportError::Unavailable(ErrorInfo::WebdavRateLimited));
                }
                break (status, headers, bytes);
            };

            if matches!(status, 301 | 302 | 303 | 307 | 308)
                && hops < MAX_REDIRECTS
                && let Some(loc) = header_val(&headers, "location")
                && let Some(next) = current.join_location(loc)
                && current.same_origin(&next)
            {
                current = next;
                hops += 1;
                continue;
            }

            if matches!(status, 401 | 403) {
                return Err(TransportError::Failed(ErrorInfo::WebdavAuth));
            }
            let etag = header_val(&headers, "etag").and_then(EtagToken::parse);
            let paginate_total = header_val(&headers, "x-nc-paginate-total")
                .and_then(|v| v.trim().parse::<usize>().ok());
            return Ok(RawReply {
                final_url: current,
                status,
                etag,
                paginate_total,
                bytes,
            });
        }
    }

    fn status_err(status: u16) -> TransportError {
        if (500..600).contains(&status) {
            TransportError::Unavailable(ErrorInfo::WebdavStatus { status })
        } else if status == 404 {
            TransportError::Failed(ErrorInfo::WebdavNotFound)
        } else {
            TransportError::Failed(ErrorInfo::WebdavStatus { status })
        }
    }

    async fn propfind_collection(
        &mut self,
        url: &ParsedUrl,
        depth: &str,
        extra: &[(&str, String)],
        pace: &mut Pace,
    ) -> Result<Option<(ParsedUrl, Vec<DavEntry>, Option<usize>)>, TransportError> {
        let mut headers = Vec::with_capacity(2 + extra.len());
        headers.push(("Depth", depth.to_owned()));
        headers.push(("Content-Type", "application/xml; charset=utf-8".into()));
        headers.extend_from_slice(extra);
        let reply = self
            .request(
                "PROPFIND",
                url,
                &headers,
                Some(PROPFIND_BODY.as_bytes()),
                pace,
            )
            .await?;
        if reply.status == 404 {
            return Ok(None);
        }
        if !(200..300).contains(&reply.status) {
            return Err(Self::status_err(reply.status));
        }
        let body_str = String::from_utf8_lossy(&reply.bytes);
        let Some(entries) = parse_multistatus(&body_str) else {
            return Err(TransportError::Failed(ErrorInfo::WebdavInvalidXml));
        };
        Ok(Some((reply.final_url, entries, reply.paginate_total)))
    }

    fn parent_collection_url(url: &ParsedUrl) -> Option<ParsedUrl> {
        let segments = decoded_segments(&url.path);
        if segments.is_empty() {
            return None;
        }
        if url.host.eq_ignore_ascii_case("dav.jianguoyun.com") && segments.len() <= 2 {
            return None;
        }
        let mut parent_path = String::from("/");
        for seg in &segments[..segments.len() - 1] {
            parent_path.push_str(&percent_encode_segment(seg));
            parent_path.push('/');
        }
        let parent = ParsedUrl {
            scheme: url.scheme.clone(),
            host: url.host.clone(),
            port: url.port,
            path: parent_path,
        };
        (parent != *url).then_some(parent)
    }

    pub async fn test_connection(&mut self, pace: &mut Pace) -> Result<(), ErrorInfo> {
        let base = self.base_url.clone();
        match self.propfind_collection(&base, "0", &[], pace).await {
            Ok(Some((_, entries, _))) => {
                if entries.iter().any(|e| e.is_collection) {
                    Ok(())
                } else {
                    Err(ErrorInfo::WebdavInvalidXml)
                }
            }
            Ok(None) => {
                if let Some(parent) = Self::parent_collection_url(&base)
                    && let Ok(Some((_, entries, _))) =
                        self.propfind_collection(&parent, "0", &[], pace).await
                    && entries.iter().any(|e| e.is_collection)
                {
                    return Ok(());
                }
                Err(ErrorInfo::WebdavNotFound)
            }
            Err(TransportError::Unavailable(e) | TransportError::Failed(e)) => Err(e),
        }
    }

    async fn mkcol_one(&mut self, url: &ParsedUrl, pace: &mut Pace) -> Result<(), TransportError> {
        let reply = self.request("MKCOL", url, &[], None, pace).await?;
        match reply.status {
            200..=299 | 405 => Ok(()),
            409 => {
                if let Some((_, entries, _)) =
                    self.propfind_collection(url, "0", &[], pace).await?
                    && entries.iter().any(|e| e.is_collection)
                {
                    return Ok(());
                }
                Err(TransportError::Failed(ErrorInfo::WebdavNotFound))
            }
            other => Err(Self::status_err(other)),
        }
    }

    pub async fn check(&mut self, pace: &mut Pace) -> Result<(), TransportError> {
        if self.known_dirs.contains("") {
            return Ok(());
        }
        let base = self.base_url.clone();
        match self.propfind_collection(&base, "0", &[], pace).await? {
            Some((_, entries, _)) => {
                if !entries.iter().any(|e| e.is_collection) {
                    return Err(TransportError::Failed(ErrorInfo::WebdavInvalidXml));
                }
            }
            None => {
                self.mkcol_one(&base, pace).await?;
            }
        }
        self.known_dirs.insert(String::new());
        Ok(())
    }

    async fn ensure_parent_dirs(
        &mut self,
        rel_file_path: &str,
        force: bool,
        pace: &mut Pace,
    ) -> Result<(), TransportError> {
        self.check(pace).await?;
        let parts: Vec<&str> = rel_file_path.split('/').collect();
        if parts.len() <= 1 {
            return Ok(());
        }
        let mut prefix = String::new();
        for dir_part in &parts[..parts.len() - 1] {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(dir_part);
            if !force && self.known_dirs.contains(&prefix) {
                continue;
            }
            let dir_url = self.resolve_url(&prefix, true)?;
            self.mkcol_one(&dir_url, pace).await?;
            self.known_dirs.insert(prefix.clone());
        }
        Ok(())
    }

    pub async fn list(
        &mut self,
        dir: &str,
        pace: &mut Pace,
    ) -> Result<Vec<Listed>, TransportError> {
        let dir_url = self.resolve_url(dir, true)?;
        let Some((final_url, mut all_entries, paginate_total)) =
            self.propfind_collection(&dir_url, "1", &[], pace).await?
        else {
            return Ok(Vec::new());
        };
        if let Some(total) = paginate_total.filter(|&t| t > all_entries.len()) {
            let mut offset = all_entries.len().saturating_sub(1).max(1);
            let mut pages = 0usize;
            while offset < total && pages < MAX_PAGINATE_PAGES {
                let extra = [
                    ("X-NC-Paginate", "true".into()),
                    ("X-NC-Paginate-Offset", offset.to_string()),
                    ("X-NC-Paginate-Count", PAGINATE_PAGE_SIZE.to_string()),
                ];
                let Some((_, batch, _)) =
                    self.propfind_collection(&final_url, "1", &extra, pace).await?
                else {
                    break;
                };
                if batch.len() <= 1 {
                    break;
                }
                offset += batch.len() - 1;
                all_entries.extend(batch);
                pages += 1;
            }
        }
        let target_segments = decoded_segments(&final_url.path);
        let mut by_name: BTreeMap<String, bool> = BTreeMap::new();
        for entry in all_entries {
            let (decoded_path, trailing_slash) = extract_href_path(&entry.href);
            let segments: Vec<&str> = decoded_path.split('/').filter(|p| !p.is_empty()).collect();
            if segments.len() != target_segments.len() + 1 {
                continue;
            }
            if segments
                .iter()
                .zip(target_segments.iter())
                .any(|(a, b)| *a != b.as_str())
            {
                continue;
            }
            let name = segments[target_segments.len()].to_owned();
            if is_ignored_name(&name) {
                continue;
            }
            let is_dir = entry.is_collection || trailing_slash;
            if !is_dir
                && let Some(raw_etag) = &entry.etag
                && let Some(parsed) = EtagToken::parse(raw_etag)
            {
                let child_rel = format!("{}/{}", dir.trim_end_matches('/'), name);
                self.etags.insert(child_rel, parsed);
            }
            by_name
                .entry(name)
                .and_modify(|existing| *existing |= is_dir)
                .or_insert(is_dir);
        }
        Ok(by_name
            .into_iter()
            .map(|(name, is_dir)| Listed { name, is_dir })
            .collect())
    }

    pub async fn read(
        &mut self,
        path: &str,
        pace: &mut Pace,
    ) -> Result<Option<Vec<u8>>, TransportError> {
        let file_url = self.resolve_url(path, false)?;
        let reply = self.request("GET", &file_url, &[], None, pace).await?;
        match reply.status {
            200..=299 => {
                if let Some(etag) = reply.etag {
                    self.etags.insert(path.to_owned(), etag);
                }
                Ok(Some(reply.bytes))
            }
            404 => {
                self.etags.remove(path);
                Ok(None)
            }
            other => Err(Self::status_err(other)),
        }
    }

    async fn put_with_optional_etag(
        &mut self,
        file_url: &ParsedUrl,
        bytes: &[u8],
        if_match: Option<&str>,
        pace: &mut Pace,
    ) -> Result<RawReply, TransportError> {
        let mut headers = vec![("Content-Type", "application/json".into())];
        if let Some(cond) = if_match {
            headers.push(("If-Match", cond.to_owned()));
        }
        self.request("PUT", file_url, &headers, Some(bytes), pace)
            .await
    }

    pub async fn write(
        &mut self,
        path: &str,
        bytes: &[u8],
        pace: &mut Pace,
    ) -> Result<(), TransportError> {
        self.ensure_parent_dirs(path, false, pace).await?;
        let file_url = self.resolve_url(path, false)?;
        let candidates = if path == META_FILE {
            self.etags
                .get(path)
                .map(EtagToken::if_match_candidates)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut reply = self
            .put_with_optional_etag(
                &file_url,
                bytes,
                candidates.first().map(String::as_str),
                pace,
            )
            .await?;
        if matches!(reply.status, 400 | 412) && candidates.len() > 1 {
            reply = self
                .put_with_optional_etag(&file_url, bytes, Some(&candidates[1]), pace)
                .await?;
        }
        if matches!(reply.status, 404 | 409) {
            self.ensure_parent_dirs(path, true, pace).await?;
            reply = self
                .put_with_optional_etag(&file_url, bytes, None, pace)
                .await?;
        }
        if (200..300).contains(&reply.status) {
            if let Some(etag) = reply.etag {
                self.etags.insert(path.to_owned(), etag);
            }
            return Ok(());
        }
        if reply.status == 412 && path == META_FILE && self.read(path, pace).await?.is_some() {
            return Ok(());
        }
        Err(Self::status_err(reply.status))
    }

    pub async fn delete(&mut self, path: &str, pace: &mut Pace) -> Result<(), TransportError> {
        let file_url = self.resolve_url(path, false)?;
        let reply = self.request("DELETE", &file_url, &[], None, pace).await?;
        match reply.status {
            200..=299 | 404 => {
                self.etags.remove(path);
                Ok(())
            }
            other => Err(Self::status_err(other)),
        }
    }
}
