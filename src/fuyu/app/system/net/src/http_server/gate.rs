use app_system_base::{Error, Result};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
};
use fuyu_system_net::http_server::{Auth, DigestEncoding, SignedPart};
use hyper::{
    StatusCode, Uri,
    header::{AUTHORIZATION, HOST, HeaderMap, HeaderName, ORIGIN},
    http::request::Parts,
};
use sha2::{Digest, Sha256};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum HmacPart {
    Text(Vec<u8>),
    Header(HeaderName),
    Method,
    Path,
    Query,
    Body,
    BodySha256,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Gate {
    Session(String),
    Bearer(String),
    Header {
        name: HeaderName,
        prefix: String,
        token: String,
    },
    Path(String),
    Hmac {
        header: HeaderName,
        secret: Vec<u8>,
        prefix: String,
        encoding: DigestEncoding,
        parts: Vec<HmacPart>,
    },
}

pub(super) struct CheckedHead {
    pub path: String,
    signature: Option<[u8; 32]>,
}

pub(super) fn from_here(uri: &Uri, headers: &HeaderMap, port: u16) -> std::result::Result<(), StatusCode> {
    let ours = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let is_ours = |host: &str| ours.iter().any(|one| one.eq_ignore_ascii_case(host));
    let mut hosts = headers.get_all(HOST).iter();
    let host = hosts.next().and_then(|host| host.to_str().ok());
    if !host.is_some_and(is_ours) || hosts.next().is_some() {
        return Err(StatusCode::FORBIDDEN);
    }
    if uri
        .authority()
        .is_some_and(|authority| !is_ours(authority.as_str()))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if headers.contains_key(ORIGIN) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

fn same(one: &[u8], other: &[u8]) -> bool {
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .fold(0, |differs, (a, b)| differs | (a ^ b))
            == 0
}

fn carries(headers: &HeaderMap, token: &str) -> bool {
    let mut given = headers.get_all(AUTHORIZATION).iter();
    let bearer = given
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token);
    given.next().is_none() && bearer.is_some_and(|bearer| same(bearer.as_bytes(), token.as_bytes()))
}

fn single_header<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    let mut all = headers.get_all(name).iter();
    let first = all.next()?.to_str().ok()?;
    all.next().is_none().then_some(first)
}

fn strip_prefix<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        return Some(value);
    }
    if prefix.ends_with(' ') {
        let rest = value.get(prefix.len()..)?;
        value[..prefix.len()]
            .eq_ignore_ascii_case(prefix)
            .then_some(rest)
    } else {
        value.strip_prefix(prefix)
    }
}

fn match_path(mount: &str, path: &str, token: &str) -> Option<String> {
    let base = if mount == "/" { "" } else { mount };
    let after = path.strip_prefix(base)?.strip_prefix('/')?;
    let (segment, tail) = match after.split_once('/') {
        Some((segment, tail)) => (segment, Some(tail)),
        None => (after, None),
    };
    if !same(segment.as_bytes(), token.as_bytes()) {
        return None;
    }
    Some(match tail {
        Some(tail) => format!("{base}/{tail}"),
        None if base.is_empty() => "/".to_owned(),
        None => base.to_owned(),
    })
}

fn decode_hex_32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let nibble = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    let bytes = text.as_bytes();
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = (nibble(bytes[i * 2])? << 4) | nibble(bytes[i * 2 + 1])?;
    }
    Some(out)
}

fn decode_base64_32(text: &str) -> Option<[u8; 32]> {
    let bytes = match text.len() {
        44 if text.ends_with('=') => STANDARD
            .decode(text)
            .or_else(|_| URL_SAFE.decode(text))
            .ok()?,
        43 => STANDARD_NO_PAD
            .decode(text)
            .or_else(|_| URL_SAFE_NO_PAD.decode(text))
            .ok()?,
        _ => return None,
    };
    bytes.try_into().ok()
}

fn hmac_key_block(key: &[u8]) -> [u8; 64] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    block
}

fn hmac_sha256_stream(key: &[u8], feed: impl FnOnce(&mut Sha256)) -> [u8; 32] {
    let block = hmac_key_block(key);
    let mut inner = Sha256::new();
    inner.update(block.map(|b| b ^ 0x36));
    feed(&mut inner);
    let inner_digest = inner.finalize();
    Sha256::new()
        .chain_update(block.map(|b| b ^ 0x5c))
        .chain_update(inner_digest)
        .finalize()
        .into()
}

fn header_name(written: &str) -> Result<HeaderName> {
    HeaderName::from_bytes(written.as_bytes())
        .map_err(|_| Error::invalid("invalid HTTP header name"))
}

impl Gate {
    pub fn compile(
        auth: Auth,
        existing_session: Option<&str>,
        make_session: impl FnOnce() -> Result<String>,
    ) -> Result<(Self, String)> {
        auth.validate().map_err(|f| Error::invalid(f.message))?;
        match auth {
            Auth::Session => {
                let token = match existing_session {
                    Some(kept) => kept.to_owned(),
                    None => make_session()?,
                };
                Ok((Self::Session(token.clone()), token))
            }
            Auth::Bearer { token } => Ok((Self::Bearer(token.clone()), token)),
            Auth::Header { name, token, prefix } => {
                let name = header_name(&name)?;
                Ok((
                    Self::Header {
                        name,
                        prefix,
                        token: token.clone(),
                    },
                    token,
                ))
            }
            Auth::Path { token } => Ok((Self::Path(token.clone()), token)),
            Auth::Hmac { header, secret, prefix, encoding, parts } => {
                let header = header_name(&header)?;
                let mut compiled = Vec::with_capacity(parts.len());
                for part in parts {
                    compiled.push(match part {
                        SignedPart::Text { text } => HmacPart::Text(text.into_bytes()),
                        SignedPart::Header { name } => HmacPart::Header(header_name(&name)?),
                        SignedPart::Method => HmacPart::Method,
                        SignedPart::Path => HmacPart::Path,
                        SignedPart::Query => HmacPart::Query,
                        SignedPart::Body => HmacPart::Body,
                        SignedPart::BodySha256 => HmacPart::BodySha256,
                        _ => return Err(Error::unsupported("unsupported HMAC signed part")),
                    });
                }
                Ok((
                    Self::Hmac {
                        header,
                        secret: secret.into_bytes(),
                        prefix,
                        encoding,
                        parts: compiled,
                    },
                    String::new(),
                ))
            }
            _ => Err(Error::unsupported("unsupported mount authentication mode")),
        }
    }

    pub fn url(&self, mount_path: &str, port: u16) -> String {
        match self {
            Self::Path(token) => {
                let base = if mount_path == "/" { "" } else { mount_path };
                format!("http://127.0.0.1:{port}{base}/{token}")
            }
            _ => format!("http://127.0.0.1:{port}{mount_path}"),
        }
    }

    pub fn session_token(&self) -> Option<&str> {
        match self {
            Self::Session(token) => Some(token),
            _ => None,
        }
    }

    pub fn path_prefix(&self, mount: &str) -> Option<String> {
        match self {
            Self::Path(token) => {
                let base = if mount == "/" { "" } else { mount };
                Some(format!("{base}/{token}"))
            }
            _ => None,
        }
    }

    pub fn stripped_header(&self) -> Option<&HeaderName> {
        match self {
            Self::Session(_) | Self::Bearer(_) => Some(&AUTHORIZATION),
            Self::Header { name, .. } => Some(name),
            Self::Path(_) | Self::Hmac { .. } => None,
        }
    }

    pub fn check_head(&self, mount: &str, head: &Parts) -> Option<CheckedHead> {
        let raw_path = head.uri.path();
        match self {
            Self::Session(token) | Self::Bearer(token) => carries(&head.headers, token).then(|| {
                CheckedHead {
                    path: raw_path.to_owned(),
                    signature: None,
                }
            }),
            Self::Header { name, prefix, token } => {
                let value = single_header(&head.headers, name)?;
                let given = strip_prefix(value, prefix)?;
                same(given.as_bytes(), token.as_bytes()).then(|| CheckedHead {
                    path: raw_path.to_owned(),
                    signature: None,
                })
            }
            Self::Path(token) => match_path(mount, raw_path, token).map(|path| CheckedHead {
                path,
                signature: None,
            }),
            Self::Hmac { header, prefix, encoding, parts, .. } => {
                let value = single_header(&head.headers, header)?;
                let encoded = strip_prefix(value, prefix)?;
                let signature = match encoding {
                    DigestEncoding::Hex => decode_hex_32(encoded)?,
                    DigestEncoding::Base64 => decode_base64_32(encoded)?,
                    _ => return None,
                };
                for part in parts {
                    if let HmacPart::Header(name) = part {
                        single_header(&head.headers, name)?;
                    }
                }
                Some(CheckedHead {
                    path: raw_path.to_owned(),
                    signature: Some(signature),
                })
            }
        }
    }
}

impl CheckedHead {
    pub fn verify_body(&self, gate: &Gate, head: &Parts, body: &[u8]) -> bool {
        let Gate::Hmac { secret, parts, .. } = gate else {
            return true;
        };
        let Some(given) = &self.signature else {
            return false;
        };
        let mut missing_header = false;
        let computed = hmac_sha256_stream(secret, |hasher| {
            if parts.is_empty() {
                hasher.update(body);
                return;
            }
            for part in parts {
                match part {
                    HmacPart::Text(bytes) => hasher.update(bytes),
                    HmacPart::Header(name) => match single_header(&head.headers, name) {
                        Some(value) => hasher.update(value.as_bytes()),
                        None => missing_header = true,
                    },
                    HmacPart::Method => hasher.update(head.method.as_str().as_bytes()),
                    HmacPart::Path => hasher.update(head.uri.path().as_bytes()),
                    HmacPart::Query => hasher.update(head.uri.query().unwrap_or("").as_bytes()),
                    HmacPart::Body => hasher.update(body),
                    HmacPart::BodySha256 => {
                        let hex: String = Sha256::digest(body)
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect();
                        hasher.update(hex.as_bytes());
                    }
                }
            }
        });
        !missing_header && same(&computed, given)
    }
}

#[cfg(test)]
mod tests {
    use hyper::{
        Request,
        header::{HeaderName, HeaderValue},
    };

    use super::*;

    fn headers(pairs: &[(HeaderName, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.append(name.clone(), HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    #[test]
    fn only_the_loopback_name_with_this_port_is_taken() {
        let path = Uri::from_static("/a");
        for host in ["127.0.0.1:81", "localhost:81", "LocalHost:81"] {
            assert_eq!(from_here(&path, &headers(&[(HOST, host)]), 81), Ok(()));
        }
        for host in [
            "127.0.0.1",
            "127.0.0.1:82",
            "other.example:81",
            "127.0.0.1.other.example:81",
            "localhost.:81",
            "[::1]:81",
        ] {
            assert!(
                from_here(&path, &headers(&[(HOST, host)]), 81).is_err(),
                "{host}"
            );
        }
        assert!(from_here(&path, &headers(&[]), 81).is_err());
        let twice = headers(&[(HOST, "127.0.0.1:81"), (HOST, "other.example")]);
        assert!(from_here(&path, &twice, 81).is_err());
        let elsewhere = Uri::from_static("http://other.example/a");
        let host = headers(&[(HOST, "127.0.0.1:81")]);
        assert!(from_here(&elsewhere, &host, 81).is_err());
        let page = headers(&[(HOST, "127.0.0.1:81"), (ORIGIN, "null")]);
        assert!(from_here(&path, &page, 81).is_err());
    }

    #[test]
    fn the_token_has_to_be_the_whole_one_and_given_once() {
        assert!(carries(&headers(&[(AUTHORIZATION, "Bearer abc")]), "abc"));
        assert!(carries(&headers(&[(AUTHORIZATION, "bearer abc")]), "abc"));
        for wrong in ["Bearer ab", "Bearer abcd", "Bearer ", "abc", "Basic abc"] {
            assert!(
                !carries(&headers(&[(AUTHORIZATION, wrong)]), "abc"),
                "{wrong}"
            );
        }
        let twice = headers(&[(AUTHORIZATION, "Bearer abc"), (AUTHORIZATION, "Bearer abc")]);
        assert!(!carries(&twice, "abc"));
        assert!(!carries(&headers(&[]), "abc"));
    }

    #[test]
    fn hmac_matches_rfc_4231_and_path_tokens_strip_cleanly() {
        let hex = |tag: [u8; 32]| -> String { tag.iter().map(|b| format!("{b:02x}")).collect() };
        assert_eq!(
            hex(hmac_sha256_stream(&[0x0b; 20], |h| h.update(b"Hi There"))),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        assert_eq!(
            hex(hmac_sha256_stream(b"Jefe", |h| h.update(b"what do ya want for nothing?"))),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(hmac_sha256_stream(&[0xaa; 131], |h| {
                h.update(b"Test Using Larger Than Block-Size Key - Hash Key First")
            })),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
        let tok = "0123456789abcdef";
        assert_eq!(match_path("/hooks", &format!("/hooks/{tok}"), tok).as_deref(), Some("/hooks"));
        assert_eq!(
            match_path("/hooks", &format!("/hooks/{tok}/push"), tok).as_deref(),
            Some("/hooks/push")
        );
        assert_eq!(match_path("/", &format!("/{tok}"), tok).as_deref(), Some("/"));
        assert_eq!(match_path("/", &format!("/{tok}/push"), tok).as_deref(), Some("/push"));
        assert_eq!(match_path("/hooks", "/hooks", tok), None);
        assert_eq!(match_path("/hooks", &format!("/hooks/{tok}extra"), tok), None);
        let req = Request::builder()
            .method("POST")
            .uri("/signed")
            .header("x-sig", "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843")
            .body(())
            .unwrap();
        let (head, ()) = req.into_parts();
        let (gate, _) = Gate::compile(
            Auth::hmac("x-sig", "Jefe-padded-16ch")
                .with_prefix("sha256="),
            None,
            || unreachable!(),
        )
        .unwrap();
        let checked = gate.check_head("/signed", &head).unwrap();
        assert!(!checked.verify_body(&gate, &head, b"what do ya want for nothing?"));
    }
}
