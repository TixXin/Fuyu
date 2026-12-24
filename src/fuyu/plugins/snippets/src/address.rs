use std::fmt::Write;

pub const MAX_URL_CHARS: usize = 2_048;
const MAX_SITES: usize = 100;
const MAX_SITE_CHARS: usize = 253;
const MAX_OFFERED_CHARS: usize = 20_000;
const PATH_SET: &[u8] = b"\"#<>?`{}^";
const QUERY_SET: &[u8] = b"\"#<>'";
const FRAGMENT_SET: &[u8] = b"\"<>`";
const FILE_ENDINGS: [&str; 50] = [
    "md", "rs", "py", "sh", "js", "ts", "tsx", "jsx", "json", "toml", "yml", "yaml", "txt", "log", "png", "jpg",
    "jpeg", "gif", "webp", "zip", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "exe", "dmg", "app", "lock",
    "html", "css", "mjs", "cs", "go", "rb", "pl", "ps1", "bat", "cmd", "dll", "so", "msi", "pkg", "heic", "mov",
    "mp4", "mp3", "wav",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub web_only: bool,
    pub blocked: Vec<String>,
    pub only: Vec<String>,
}

struct Parts<'a> {
    scheme: String,
    user: Option<&'a str>,
    host: String,
    port: Option<u16>,
    path: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
}

fn parts(text: &str) -> Option<Parts<'_>> {
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("https".to_owned(), text),
    };
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.trim_start_matches(['/', '\\']);
    let (authority, rest) = rest.split_at(rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len()));
    let (user, place) = match authority.rsplit_once('@') {
        Some((user, place)) => (Some(user), place),
        None => (None, authority),
    };
    let (host, port) = match place.split_once(':') {
        Some((host, "")) => (host, None),
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => (host, Some(port.parse::<u16>().ok()?)),
        Some(_) => return None,
        None => (place, None),
    };
    let host = host.to_lowercase();
    if host.contains(['<', '>', '"', '{', '}', '|', '^', '`', '%', '[', ']']) || !(host.contains('.') || host == "localhost") {
        return None;
    }
    let (rest, fragment) = match rest.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment)),
        None => (rest, None),
    };
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    Some(Parts { scheme, user, host, port, path, query, fragment })
}

fn encode(into: &mut String, text: &str, set: &[u8]) {
    for byte in text.bytes() {
        if byte.is_ascii_graphic() && !set.contains(&byte) {
            into.push(char::from(byte));
        } else {
            let _ = write!(into, "%{byte:02X}");
        }
    }
}

fn resolved(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut kept: Vec<&str> = Vec::new();
    let mut pieces = path.strip_prefix('/').unwrap_or(&path).split('/').peekable();
    while let Some(piece) = pieces.next() {
        let dotted = piece.to_ascii_lowercase().replace("%2e", ".");
        match dotted.as_str() {
            "." => {}
            ".." => {
                kept.pop();
            }
            _ => kept.push(piece),
        }
        if pieces.peek().is_none() && (dotted == "." || dotted == "..") {
            kept.push("");
        }
    }
    format!("/{}", kept.join("/"))
}

pub fn normalize(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_URL_CHARS || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let parts = parts(text)?;
    let mut url = format!("{}://", parts.scheme);
    if let Some(user) = parts.user {
        url.push_str(user);
        url.push('@');
    }
    url.push_str(&parts.host);
    let usual = if parts.scheme == "http" { 80 } else { 443 };
    if let Some(port) = parts.port.filter(|port| *port != usual) {
        let _ = write!(url, ":{port}");
    }
    encode(&mut url, &resolved(parts.path), PATH_SET);
    if let Some(query) = parts.query {
        url.push('?');
        encode(&mut url, query, QUERY_SET);
    }
    if let Some(fragment) = parts.fragment {
        url.push('#');
        encode(&mut url, fragment, FRAGMENT_SET);
    }
    Some(url)
}

pub fn host(url: &str) -> String {
    parts(url).map(|parts| parts.host).unwrap_or_default()
}

fn short_host(url: &str) -> String {
    let host = host(url);
    host.strip_prefix("www.").map_or_else(|| host.clone(), str::to_owned)
}

pub fn label(url: &str) -> String {
    let host = short_host(url);
    let path = parts(url).map(|parts| parts.path).unwrap_or_default();
    let pieces: Vec<&str> = path.split('/').filter(|piece| !piece.is_empty()).collect();
    if pieces.is_empty() {
        return host;
    }
    let head = pieces[..pieces.len().min(2)].join("/");
    let rest = pieces.get(2..).unwrap_or_default().join("/");
    [host, head, rest].into_iter().filter(|piece| !piece.is_empty()).collect::<Vec<_>>().join(" › ")
}

fn site(written: &str) -> String {
    let lower = written.to_lowercase();
    let bare = match lower.split_once("://") {
        Some((_, rest)) => rest,
        None => &lower,
    };
    let bare = bare.split(['/', '?', '#']).next().unwrap_or_default();
    let bare = bare.rsplit('@').next().unwrap_or_default();
    let bare = bare.split(':').next().unwrap_or_default();
    let bare = bare.strip_prefix("*.").unwrap_or(bare);
    bare.strip_prefix("www.").unwrap_or(bare).trim_matches('.').to_owned()
}

pub fn sites(written: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let pieces = written.iter().flat_map(|line| line.split(|c: char| c.is_whitespace() || ",，;；".contains(c)));
    for piece in pieces {
        let site = site(piece);
        if site.is_empty() || site.len() > MAX_SITE_CHARS || kept.contains(&site) {
            continue;
        }
        if kept.len() == MAX_SITES {
            break;
        }
        kept.push(site);
    }
    kept
}

fn matches(host: &str, site: &str) -> bool {
    host == site || host.strip_suffix(site).is_some_and(|front| front.ends_with('.'))
}

fn bare_host(text: &str) -> bool {
    let (name, rest) = text.split_at(text.find([':', '/', '?', '#']).unwrap_or(text.len()));
    let rest = match rest.strip_prefix(':') {
        Some(after) => {
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            if !(2..=5).contains(&digits) {
                return false;
            }
            &after[digits..]
        }
        None => rest,
    };
    if !(rest.is_empty() || rest.starts_with(['/', '?', '#'])) {
        return false;
    }
    let Some((labels, ending)) = name.rsplit_once('.') else {
        return false;
    };
    let labelled = labels.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    });
    let ending = ending.to_ascii_lowercase();
    labelled
        && (2..=24).contains(&ending.len())
        && ending.bytes().all(|b| b.is_ascii_alphabetic())
        && !FILE_ENDINGS.contains(&ending.as_str())
}

pub fn offered(text: &str, rules: &Rules) -> Option<String> {
    let text = text.trim();
    if text.len() > MAX_OFFERED_CHARS || !text.contains('.') || text.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let web = lower.starts_with("http://") || lower.starts_with("https://");
    if !web && (rules.web_only || !bare_host(text)) {
        return None;
    }
    let url = normalize(text)?;
    let host = short_host(&url);
    let listed = |list: &[String]| list.iter().any(|site| matches(&host, site));
    if listed(&rules.blocked) || !rules.only.is_empty() && !listed(&rules.only) {
        return None;
    }
    Some(url)
}
