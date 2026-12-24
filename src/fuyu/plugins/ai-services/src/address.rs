use fuyu_contracts_ai::codes;

pub const MAX_ADDRESS: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub origin: String,
    pub host: String,
    pub pinned: String,
    pub local: bool,
    path: String,
}

impl Address {
    pub fn custom(raw: &str) -> Result<Self, &'static str> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(codes::URL_EMPTY);
        }
        if raw.len() > MAX_ADDRESS {
            return Err(codes::URL_LONG);
        }
        if raw.chars().any(|letter| letter.is_whitespace() || letter.is_control() || letter == '\\') {
            return Err(codes::URL_FULL);
        }
        let (scheme, rest) = raw.split_once("://").ok_or(codes::URL_FULL)?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme.is_empty() || !scheme.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(codes::URL_FULL);
        }
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        if authority.contains('@') {
            return Err(codes::URL_CREDENTIALS);
        }
        let (host, port) = host_and_port(authority).ok_or(codes::URL_FULL)?;
        let local = is_local(&host);
        let usual = match scheme.as_str() {
            "https" => 443,
            "http" if local => 80,
            _ => return Err(codes::URL_SCHEME),
        };
        if tail.contains(['?', '#']) {
            return Err(codes::URL_QUERY);
        }
        let pinned = format!("{host}:{}", port.unwrap_or(usual));
        let host = match port.filter(|port| *port != usual) {
            Some(port) => format!("{host}:{port}"),
            None => host,
        };
        Ok(Self { origin: format!("{scheme}://{host}"), host, pinned, local, path: tail.trim_end_matches('/').to_owned() })
    }

    pub fn completions(&self) -> String {
        let whole = if self.path.ends_with(COMPLETIONS) { "" } else { COMPLETIONS };
        format!("{}{}{whole}", self.origin, self.path)
    }

    pub fn models(&self) -> String {
        let path = self.path.strip_suffix(COMPLETIONS).unwrap_or(&self.path);
        let whole = if path.ends_with(MODELS) { "" } else { MODELS };
        format!("{}{path}{whole}", self.origin)
    }
}

const COMPLETIONS: &str = "/chat/completions";
const MODELS: &str = "/models";

pub fn is_local_address(raw: &str) -> bool {
    Address::custom(raw).is_ok_and(|address| address.local)
}

fn is_local(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

fn host_and_port(authority: &str) -> Option<(String, Option<u16>)> {
    let (host, port) = if authority.starts_with('[') {
        let end = authority.find(']')? + 1;
        let inside = &authority[1..end - 1];
        let fits = inside.contains(':') && inside.bytes().all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b':' | b'.'));
        if !fits {
            return None;
        }
        (&authority[..end], &authority[end..])
    } else {
        let end = authority.find(':').unwrap_or(authority.len());
        let (host, port) = authority.split_at(end);
        if host.is_empty() || !host.chars().all(|letter| letter.is_alphanumeric() || matches!(letter, '-' | '.' | '_')) {
            return None;
        }
        (host, port)
    };
    let port = match port.strip_prefix(':') {
        Some("") => None,
        Some(digits) if digits.bytes().all(|byte| byte.is_ascii_digit()) => Some(digits.parse().ok()?),
        None if port.is_empty() => None,
        _ => return None,
    };
    Some((host.to_lowercase(), port))
}
