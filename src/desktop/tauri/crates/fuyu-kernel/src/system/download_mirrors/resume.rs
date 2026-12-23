use reqwest::{
    header::{CONTENT_RANGE, RANGE},
    RequestBuilder, Response, StatusCode,
};

pub async fn send_from(request: RequestBuilder, have: u64) -> Result<(Response, u64), reqwest::Error> {
    let ranged = if have > 0 { request.try_clone() } else { None };
    if let Some(ranged) = ranged {
        let response = ranged.header(RANGE, format!("bytes={have}-")).send().await?;
        let continues = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with(&format!("bytes {have}-")));
        match response.status() {
            StatusCode::PARTIAL_CONTENT if continues => return Ok((response, have)),
            StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE => {}
            _ => return Ok((response, 0)),
        }
    }
    Ok((request.send().await?, 0))
}

pub fn after_skipping<'a>(skip: &mut u64, chunk: &'a [u8]) -> &'a [u8] {
    let cut = usize::try_from(*skip).unwrap_or(usize::MAX).min(chunk.len());
    *skip -= cut as u64;
    &chunk[cut..]
}
