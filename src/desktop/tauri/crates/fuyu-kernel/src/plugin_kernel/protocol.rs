use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use plugin_base::{Event, HostState};
use serde_json::Value;

pub const SCHEME: &str = "fuyu-plugin";
pub const CSP: &str = "default-src 'none'; script-src 'self' fuyu-plugin: http://fuyu-plugin.localhost; style-src 'self' 'unsafe-inline' fuyu-plugin: http://fuyu-plugin.localhost; img-src 'self' data: blob: fuyu-plugin: http://fuyu-plugin.localhost https:; font-src 'self' data: fuyu-plugin: http://fuyu-plugin.localhost; media-src 'self' data: blob: fuyu-plugin: http://fuyu-plugin.localhost";
const CLIENTS: &str = "clients";
const PACKAGES: &str = "packages";
const PRIVATE_DIR: &str = "data";
const DEV_DIR: &str = "dev";
const DEV_ID_SEGMENTS: [usize; 2] = [1, 2];
const RESERVED_DIRS: [&str; 7] = ["data", "packages", "__shared", "dev", "builtin", "try", "desktop-media"];
const TRY_DIR: &str = "try";
const DESKTOP_MEDIA_DIR: &str = "desktop-media";
const TRY_CACHE: [&str; 3] = [PRIVATE_DIR, "updater", TRY_DIR];
const TRY_FILES: [&str; 3] = ["index.html", "try.js", "try.css"];
const TRY_ORIGINS: [&str; 2] = ["fuyu-plugin://localhost", "http://fuyu-plugin.localhost"];
const PRIVATE_FILES: [&str; 3] = ["plugins.yml", "safe-mode.json", "bisect.json"];

const SHIMS: [(&str, &str); 3] = [
    ("__shared/react.js", include_str!("../../../../../../../packages/plugin-base/src/client/shims/react.js")),
    ("__shared/react-jsx-runtime.js", include_str!("../../../../../../../packages/plugin-base/src/client/shims/react-jsx-runtime.js")),
    ("__shared/ui.js", include_str!("../../../../../../../packages/plugin-base/src/client/shims/ui.js")),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub access_control_allow_origin: &'static str,
    pub x_content_type_options: &'static str,
    pub csp: String,
    pub body: Vec<u8>,
    pub content_length: usize,
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        _ => "application/octet-stream",
    }
}

fn runs_in_a_page(path: &str) -> bool {
    mime(path).starts_with("text/")
}

fn decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            out.push(u8::from_str_radix(value.get(index + 1..index + 3)?, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn relative_path(uri_path: &str) -> Option<String> {
    clean(decode(uri_path.trim_start_matches('/'))?)
}

fn clean(path: String) -> Option<String> {
    let parts = Path::new(&path).components().collect::<Vec<_>>();
    if path.is_empty() || path.contains('\\') || path.contains(':') || path.split('/').any(str::is_empty) || parts.iter().any(|part| !matches!(part, Component::Normal(_))) {
        return None;
    }
    Some(path)
}

fn private_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    PRIVATE_FILES.iter().any(|file| name == *file || name.starts_with(&format!("{file}.")))
}

fn reserved_dir(name: &str) -> bool {
    RESERVED_DIRS.iter().any(|dir| name.eq_ignore_ascii_case(dir))
}

fn denied(relative: &str) -> bool {
    match relative.split_once('/') {
        None => private_file(relative),
        Some((dir, _)) => dir.eq_ignore_ascii_case(PRIVATE_DIR),
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listed {
    pub dirs: BTreeSet<String>,
    pub files: BTreeSet<String>,
}

impl Listed {
    const EMPTY: Self = Self { dirs: BTreeSet::new(), files: BTreeSet::new() };

    fn add(&mut self, path: &str) {
        match path.split_once('/') {
            None => {
                self.files.insert(path.to_owned());
            }
            Some((dir, _)) => {
                self.dirs.insert(dir.to_owned());
            }
        }
    }

    fn contains(&self, relative: &str) -> bool {
        match relative.split_once('/') {
            None => self.files.contains(relative),
            Some((dir, _)) => self.dirs.contains(dir),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mount {
    pub root: PathBuf,
    pub listed: Listed,
}

impl Mount {
    fn permits(&self, inner: &str) -> bool {
        !denied(inner) && self.listed.contains(inner)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Allowed {
    pub listed: Listed,
    pub mounts: BTreeMap<String, Mount>,
    pub held: BTreeSet<String>,
}

fn dev_prefix(prefix: &str) -> Option<String> {
    let prefix = clean(prefix.to_owned())?;
    let id = prefix.strip_prefix(DEV_DIR)?.strip_prefix('/')?;
    DEV_ID_SEGMENTS.contains(&id.split('/').count()).then_some(prefix)
}

fn inner_of<'a>(relative: &'a str, prefix: &str) -> Option<&'a str> {
    relative.strip_prefix(prefix)?.strip_prefix('/').filter(|inner| !inner.is_empty())
}

impl Allowed {
    const EMPTY: Self = Self { listed: Listed::EMPTY, mounts: BTreeMap::new(), held: BTreeSet::new() };

    pub fn from_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Self {
        Self::from_parts([], paths)
    }

    pub fn from_parts<'a>(roots: impl IntoIterator<Item = (&'a str, &'a str)>, paths: impl IntoIterator<Item = &'a str>) -> Self {
        let mut allowed = Self::default();
        for (prefix, dir) in roots {
            if let (Some(prefix), true) = (dev_prefix(prefix), Path::new(dir).is_absolute()) {
                allowed.mounts.insert(prefix, Mount { root: PathBuf::from(dir), listed: Listed::default() });
            }
        }
        for path in paths.into_iter().filter_map(|path| clean(path.to_owned())).filter(|path| !denied(path)) {
            if let Some((prefix, inner)) = allowed.mount_key(&path) {
                if let Some(mount) = allowed.mounts.get_mut(&prefix) {
                    mount.listed.add(&inner);
                }
                continue;
            }
            match path.split_once('/') {
                Some((dir, _)) if reserved_dir(dir) => {}
                _ => allowed.listed.add(&path),
            }
        }
        allowed
    }

    fn mount_key(&self, relative: &str) -> Option<(String, String)> {
        self.mounts
            .keys()
            .filter_map(|prefix| Some((prefix.clone(), inner_of(relative, prefix)?.to_owned())))
            .max_by_key(|(prefix, _)| prefix.len())
    }

    fn mount(&self, relative: &str) -> Option<(&Mount, String)> {
        let (prefix, inner) = self.mount_key(relative)?;
        Some((self.mounts.get(&prefix)?, inner))
    }

    fn holds_back(&self, relative: &str) -> bool {
        runs_in_a_page(relative)
            && self.held.iter().any(|dir| {
                relative.get(..dir.len()).is_some_and(|start| start.eq_ignore_ascii_case(dir)) && relative.as_bytes().get(dir.len()) == Some(&b'/')
            })
    }

    pub fn permits(&self, relative: &str) -> bool {
        if denied(relative) || self.holds_back(relative) {
            return false;
        }
        match relative.split_once('/') {
            None => self.listed.contains(relative),
            Some((dir, _)) => dir == PACKAGES || self.listed.contains(relative),
        }
    }
}

static REGISTERED: Mutex<Allowed> = Mutex::new(Allowed::EMPTY);

pub fn registered() -> Allowed {
    REGISTERED.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn register(allowed: Allowed) {
    *REGISTERED.lock().unwrap_or_else(PoisonError::into_inner) = allowed;
}

pub fn client_paths(params: &Value) -> Allowed {
    let roots = params["roots"].as_array().into_iter().flatten().filter_map(|root| Some((root["prefix"].as_str()?, root["dir"].as_str()?)));
    let held = params["held"].as_array().into_iter().flatten().filter_map(|dir| clean(dir.as_str()?.to_owned())).collect();
    Allowed { held, ..Allowed::from_parts(roots, params["paths"].as_array().into_iter().flatten().filter_map(Value::as_str)) }
}

pub fn observe(event: &Event) {
    match event {
        Event::Notification { method, params } if method == CLIENTS => register(client_paths(params)),
        Event::State(HostState::Ready { .. }) | Event::Notification { .. } | Event::Stderr(_) => {}
        Event::State(_) => register(Allowed::default()),
    }
}

fn inside(root: &Path, file: &Path) -> Option<String> {
    let parts = file.strip_prefix(root).ok()?.components().map(|part| part.as_os_str().to_str()).collect::<Option<Vec<_>>>()?;
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn locate(root: &Path, relative: &str, allowed: &Allowed) -> Option<PathBuf> {
    if !allowed.permits(relative) {
        return None;
    }
    let root = std::fs::canonicalize(root).ok()?;
    let file = std::fs::canonicalize(root.join(relative)).ok()?;
    let real = inside(&root, &file)?;
    (allowed.permits(&real) && file.is_file()).then_some(file)
}

fn locate_mounted(data_root: &Path, mount: &Mount, inner: &str) -> Option<PathBuf> {
    if !mount.permits(inner) {
        return None;
    }
    let root = std::fs::canonicalize(&mount.root).ok()?;
    let file = std::fs::canonicalize(root.join(inner)).ok()?;
    let real = inside(&root, &file)?;
    if std::fs::canonicalize(data_root).is_ok_and(|data| file.starts_with(data)) {
        return None;
    }
    (mount.permits(&real) && file.is_file()).then_some(file)
}

fn respond_with(status: u16, content_type: &'static str, body: Vec<u8>, head: bool) -> ProtocolResponse {
    respond_csp(status, content_type, body, head, CSP.to_owned())
}

fn respond_csp(status: u16, content_type: &'static str, body: Vec<u8>, head: bool, csp: String) -> ProtocolResponse {
    let content_length = body.len();
    ProtocolResponse {
        status,
        content_type,
        access_control_allow_origin: "*",
        x_content_type_options: "nosniff",
        csp,
        body: if head { Vec::new() } else { body },
        content_length,
    }
}

fn missing(head: bool) -> ProtocolResponse {
    respond_with(404, "text/plain; charset=utf-8", b"not found".to_vec(), head)
}

fn try_file(relative: &str) -> Option<(&str, &str)> {
    let mut parts = relative.split('/');
    if parts.next()? != TRY_DIR {
        return None;
    }
    let (id, name) = (parts.next()?, parts.next()?);
    let hex = id.len() == 64 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    (parts.next().is_none() && hex && TRY_FILES.contains(&name)).then_some((id, name))
}

fn locate_try(root: &Path, id: &str, name: &str) -> Option<PathBuf> {
    let base = std::fs::canonicalize(TRY_CACHE.iter().fold(root.to_path_buf(), |path, part| path.join(part))).ok()?;
    let file = std::fs::canonicalize(base.join(id).join(name)).ok()?;
    (file == base.join(id).join(name) && file.is_file()).then_some(file)
}

pub fn try_csp(id: &str) -> String {
    let own = TRY_ORIGINS.iter().map(|origin| format!("{origin}/{TRY_DIR}/{id}/")).collect::<Vec<_>>().join(" ");
    format!("default-src 'none'; script-src 'self' {own}; style-src 'self' {own}; img-src 'self' data:; font-src data:; media-src data:; connect-src 'none'; base-uri 'none'; form-action 'none'; sandbox allow-scripts")
}

fn serve_try(root: &Path, id: &str, name: &str, head: bool) -> ProtocolResponse {
    let content_type = if name == TRY_FILES[0] { "text/html; charset=utf-8" } else { mime(name) };
    match locate_try(root, id, name).map(std::fs::read) {
        Some(Ok(bytes)) => respond_csp(200, content_type, bytes, head, try_csp(id)),
        _ => missing(head),
    }
}

fn desktop_media_parts(relative: &str) -> Option<(&str, usize)> {
    let mut parts = relative.split('/');
    if parts.next()? != DESKTOP_MEDIA_DIR {
        return None;
    }
    let (grant_id, index_str) = (parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let index = index_str.parse::<usize>().ok()?;
    Some((grant_id, index))
}

pub type DesktopMediaReader<'a> = &'a dyn Fn(&str, usize) -> Option<(&'static str, Vec<u8>)>;

pub fn serve(
    root: Option<&Path>,
    allowed: &Allowed,
    method: &str,
    uri_path: &str,
    desktop_media: Option<DesktopMediaReader>,
) -> ProtocolResponse {
    let head = method == "HEAD";
    if method != "GET" && !head {
        return respond_with(405, "text/plain; charset=utf-8", Vec::new(), head);
    }
    let Some(relative) = relative_path(uri_path) else { return missing(head) };
    if let Some((grant_id, index)) = desktop_media_parts(&relative) {
        return match desktop_media.and_then(|read| read(grant_id, index)) {
            Some((content_type, bytes)) => respond_with(200, content_type, bytes, head),
            None => missing(head),
        };
    }
    let Some(root) = root else { return missing(head) };
    if let Some((id, name)) = try_file(&relative) {
        return serve_try(root, id, name, head);
    }
    if let Some((_, text)) = SHIMS.iter().find(|(path, _)| *path == relative) {
        return respond_with(200, mime(&relative), text.as_bytes().to_vec(), head);
    }
    let found = match allowed.mount(&relative) {
        Some((mount, inner)) => locate_mounted(root, mount, &inner),
        None => locate(root, &relative, allowed),
    };
    match found.map(std::fs::read) {
        Some(Ok(bytes)) => respond_with(200, mime(&relative), bytes, head),
        _ => missing(head),
    }
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
