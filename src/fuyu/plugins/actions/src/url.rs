pub const WEB: &[&str] = &["https", "http"];
pub const OPEN: &[&str] = &["https", "http", "mailto"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub scheme: String,
    pub host: Option<String>,
}

fn scheme_of(text: &str) -> Option<&str> {
    let (scheme, _) = text.split_once(':')?;
    let mut bytes = scheme.bytes();
    let first = bytes.next()?.is_ascii_lowercase();
    let rest = bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'.' | b'-'));
    (first && rest).then_some(scheme)
}

fn normalize(authority: &str, scheme: &str) -> Option<String> {
    let lower = authority.to_lowercase();
    let (host, port) = match lower.strip_prefix('[') {
        Some(rest) => {
            let (inside, after) = rest.split_once(']')?;
            if !inside.bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.') || inside.is_empty() {
                return None;
            }
            let port = match after {
                "" => None,
                other => Some(other.strip_prefix(':')?),
            };
            (format!("[{inside}]"), port)
        }
        None => match lower.split_once(':') {
            Some((host, port)) => (host.to_owned(), Some(port)),
            None => (lower.clone(), None),
        },
    };
    let bad = |c: char| c.is_control() || matches!(c, '<' | '>' | '^' | '|' | '#' | '/' | '?');
    if host.is_empty() || (!host.starts_with('[') && host.chars().any(|c| bad(c) || c == ':' || c == '[' || c == ']')) {
        return None;
    }
    let port = match port {
        None | Some("") => None,
        Some(digits) => Some(digits.parse::<u16>().ok()?),
    };
    let default = if scheme == "https" { 443 } else { 80 };
    Some(match port.filter(|port| *port != default) {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

pub fn target(text: &str, schemes: &[&str]) -> Result<Target, String> {
    if text.is_empty() {
        return Err("must be a URL".into());
    }
    let open = text.find("{{");
    let fixed = &text[..open.unwrap_or(text.len())];
    let allowed = schemes.join(", ");
    let scheme = scheme_of(fixed).ok_or_else(|| format!("must start with a written-out, lowercase scheme ({allowed})"))?;
    if !schemes.contains(&scheme) {
        return Err(format!("the scheme must be one of {allowed}"));
    }
    if scheme == "mailto" {
        return Ok(Target { scheme: scheme.into(), host: None });
    }
    let rest = fixed.strip_prefix(scheme).and_then(|rest| rest.strip_prefix("://")).ok_or_else(|| format!("must be {scheme}://<host>/…"))?;
    let end = rest.find(['/', '?', '#']);
    if end.is_none() && open.is_some() {
        return Err("the host must be written out and end with /, ? or # before any {{…}}".into());
    }
    let authority = &rest[..end.unwrap_or(rest.len())];
    if authority.is_empty() || authority.chars().any(|c| c.is_whitespace() || matches!(c, '\\' | '@' | '%' | '{' | '}')) {
        return Err("the host must be written out, without a user name, spaces or backslashes".into());
    }
    let host = normalize(authority, scheme).ok_or_else(|| "the host is not valid".to_owned())?;
    Ok(Target { scheme: scheme.into(), host: Some(host) })
}

pub fn same_target(template: &str, url: &str) -> bool {
    let Ok(expected) = target(template, OPEN) else { return false };
    let Some(scheme) = scheme_of(url) else { return false };
    if scheme != expected.scheme || url.chars().any(char::is_control) {
        return false;
    }
    match &expected.host {
        None => true,
        Some(host) => {
            let Some(rest) = url.strip_prefix(scheme).and_then(|rest| rest.strip_prefix("://")) else { return false };
            let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
            !authority.contains(['\\', '@']) && normalize(authority, scheme).as_ref() == Some(host)
        }
    }
}

pub fn join(base: &str, location: &str) -> Option<String> {
    let location = location.trim();
    let scheme = scheme_of(base)?;
    if let Some(found) = location.split_once(':').map(|(head, _)| head.to_ascii_lowercase())
        && !found.contains(['/', '?', '#'])
    {
        let rest = &location[found.len() + 1..];
        return Some(format!("{found}:{rest}"));
    }
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("{scheme}://{rest}"));
    }
    let after = base.strip_prefix(scheme)?.strip_prefix("://")?;
    let host_end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let root = format!("{scheme}://{}", &after[..host_end]);
    let path = &after[host_end..];
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    if location.starts_with('/') {
        return Some(format!("{root}{location}"));
    }
    if location.starts_with(['?', '#']) {
        return Some(format!("{root}{path}{location}"));
    }
    let folder = path.rfind('/').map_or("/", |at| &path[..=at]);
    Some(format!("{root}{folder}{location}"))
}
