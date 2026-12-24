use hyper::{
    StatusCode, Uri,
    header::{AUTHORIZATION, HOST, HeaderMap, ORIGIN},
};

pub(super) fn from_here(uri: &Uri, headers: &HeaderMap, port: u16) -> Result<(), StatusCode> {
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

pub(super) fn carries(headers: &HeaderMap, token: &str) -> bool {
    let mut given = headers.get_all(AUTHORIZATION).iter();
    let bearer = given
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token);
    given.next().is_none() && bearer.is_some_and(|bearer| same(bearer.as_bytes(), token.as_bytes()))
}

#[cfg(test)]
mod tests {
    use hyper::header::{HeaderName, HeaderValue};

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
}
