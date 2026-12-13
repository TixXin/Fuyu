use std::path::Path;

use fuyu_kernel::plugin_kernel::protocol as core;
use tauri::http::{header, HeaderValue, Request, Response, StatusCode};

pub(crate) use core::{observe, try_csp, CSP, SCHEME};

fn to_http_response(res: core::ProtocolResponse) -> Response<Vec<u8>> {
    let mut response = Response::new(res.body);
    *response.status_mut() = StatusCode::from_u16(res.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(res.content_type));
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static(res.access_control_allow_origin));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    let csp = HeaderValue::from_str(&res.csp).unwrap_or_else(|_| HeaderValue::from_static(CSP));
    headers.insert(header::CONTENT_SECURITY_POLICY, csp);
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static(res.x_content_type_options));
    if let Ok(value) = HeaderValue::from_str(&res.content_length.to_string()) {
        headers.insert(header::CONTENT_LENGTH, value);
    }
    response
}

pub(crate) fn respond(root: Option<&Path>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let desktop_media = |grant_id: &str, index: usize| {
        if !crate::desktop_widgets::media::is_valid_grant_id(grant_id) {
            return None;
        }
        crate::desktop_widgets::media::read_media_asset(grant_id, index)
    };
    let res = core::serve(root, &core::registered(), request.method().as_str(), request.uri().path(), Some(&desktop_media));
    to_http_response(res)
}
