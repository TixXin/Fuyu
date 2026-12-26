use app_system_base::{Error, Result, blob::Blobs};
use bytes::Bytes;
use fuyu_system_base::Content;
use fuyu_system_net::http_server::Response;
use http_body_util::Full;
use hyper::{
    StatusCode,
    header::{HeaderMap, HeaderName, HeaderValue},
};

const KEPT: [&str; 7] = [
    "connection",
    "content-length",
    "keep-alive",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "te",
];

#[derive(Debug, Clone)]
pub(super) struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Reply {
    pub fn plain(status: StatusCode) -> Self {
        let reason = status.canonical_reason().unwrap_or("");
        Self {
            status,
            headers: HeaderMap::new(),
            body: Bytes::from_static(reason.as_bytes()),
        }
    }

    pub fn read(owner: &str, response: Response, blobs: &Blobs, limit: usize) -> Result<Self> {
        let status = StatusCode::from_u16(response.status)
            .ok()
            .filter(|status| (200..600).contains(&status.as_u16()))
            .ok_or_else(|| Error::invalid("the status is 200 to 599"))?;
        let mut headers = HeaderMap::new();
        for (name, value) in &response.headers {
            let name = HeaderName::from_bytes(name.as_bytes())
                .ok()
                .filter(|name| !KEPT.contains(&name.as_str()))
                .ok_or_else(|| Error::invalid(format!("{name:?} cannot be sent")))?;
            let value = HeaderValue::from_str(value)
                .map_err(|_| Error::invalid(format!("the value of {name} cannot be sent")))?;
            headers.append(name, value);
        }
        let too_large = || Error::invalid(format!("the body is at most {limit} bytes"));
        let body = match response.body {
            None => Bytes::new(),
            Some(Content::Text(text)) => Bytes::from(text.into_bytes()),
            Some(Content::Bytes(bytes)) => Bytes::from(bytes.0),
            Some(Content::Blob(id)) => {
                if blobs.size(owner, id)? > limit as u64 {
                    return Err(too_large());
                }
                Bytes::from(blobs.bytes(owner, id)?.to_vec())
            }
        };
        if body.len() > limit {
            return Err(too_large());
        }
        Ok(Self {
            status,
            headers,
            body,
        })
    }

    pub fn into_response(self) -> hyper::Response<Full<Bytes>> {
        let mut response = hyper::Response::new(Full::new(self.body));
        *response.status_mut() = self.status;
        *response.headers_mut() = self.headers;
        response
    }
}
