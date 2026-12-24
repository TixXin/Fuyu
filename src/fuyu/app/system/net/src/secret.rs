use std::net::IpAddr;

use app_system_base::{Error, Result};
use fuyu_system_net::net::SecretHeader;
use reqwest::{Url, header};

use crate::{body::Sources, proxy::bare_host};

pub fn check(url: &Url, asked: &[SecretHeader], written: &[(String, String)]) -> Result<()> {
    if asked.is_empty() {
        return Ok(());
    }
    if written
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(header::HOST.as_str()))
    {
        return Err(Error::invalid(
            "a request with a secret header cannot set the Host header",
        ));
    }
    for one in asked {
        if name_of(one)? == header::HOST {
            return Err(Error::invalid("a secret cannot be the Host header"));
        }
        let (host, port) = pinned(&one.host).ok_or_else(|| {
            Error::invalid("a secret header needs the host it may be sent to, with nothing else")
        })?;
        if url.host_str() != Some(host.as_str())
            || port.is_some_and(|port| url.port_or_known_default() != Some(port))
        {
            return Err(Error::invalid(format!(
                "the secret named {} may only be sent to {}, not to the host of this request",
                one.secret, one.host
            )));
        }
    }
    Ok(())
}

pub fn may_carry(url: &Url) -> bool {
    url.scheme() == "https"
        || url.host_str().is_some_and(|host| {
            let host = bare_host(host);
            host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        })
}

pub fn fill(owner: &str, asked: &[SecretHeader], sources: &dyn Sources) -> Result<header::HeaderMap> {
    let mut filled = header::HeaderMap::new();
    for one in asked {
        let secret = sources.secret(owner, &one.secret)?;
        let mut value = header::HeaderValue::from_bytes(format!("{}{secret}", one.prefix).as_bytes())
            .map_err(|_| {
                Error::invalid(format!(
                    "the secret named {} and its prefix cannot be sent in a header",
                    one.secret
                ))
            })?;
        value.set_sensitive(true);
        filled.insert(name_of(one)?, value);
    }
    Ok(filled)
}

fn name_of(one: &SecretHeader) -> Result<header::HeaderName> {
    header::HeaderName::from_bytes(one.name.as_bytes())
        .map_err(|_| Error::invalid(format!("{} is not a header that can be sent", one.name)))
}

fn pinned(spec: &str) -> Option<(String, Option<u16>)> {
    if spec.contains(['/', '\\', '@', '?', '#']) || spec.contains(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(&format!("http://{spec}/")).ok()?;
    let port = match spec.rsplit_once(':') {
        Some((_, port)) if !spec.ends_with(']') => Some(port.parse().ok()?),
        _ => None,
    };
    Some((url.host_str()?.to_owned(), port))
}
