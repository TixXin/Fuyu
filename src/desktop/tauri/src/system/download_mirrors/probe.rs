use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::config::{mirror_name, MirrorProbeResult, DIRECT, MIRROR_PREFIXES};

const PROBE_TARGET: &str = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.v3.json";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const USER_AGENT: &str = concat!("Fuyu/", env!("CARGO_PKG_VERSION"));

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn build_probe_client() -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(PROBE_TIMEOUT)
        .read_timeout(PROBE_TIMEOUT)
        .timeout(PROBE_TIMEOUT)
        .user_agent(USER_AGENT);
    if let Some(proxy) = crate::system::updater::reqwest_proxy().map_err(|error| error.to_string())? {
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|error| format!("Could not create probe HTTP client: {error}"))
}

async fn probe_one(client: reqwest::Client, id: &'static str, url: String) -> MirrorProbeResult {
    let started = Instant::now();
    let head = client.head(&url).send().await;
    let response = match head {
        Ok(res)
            if res.status() == reqwest::StatusCode::METHOD_NOT_ALLOWED
                || res.status() == reqwest::StatusCode::NOT_IMPLEMENTED =>
        {
            client.get(&url).header(reqwest::header::RANGE, "bytes=0-63").send().await
        }
        other => other,
    };
    let checked_at = now_ms();
    match response {
        Ok(res) if res.status().is_success() || res.status() == reqwest::StatusCode::PARTIAL_CONTENT => MirrorProbeResult {
            id: id.to_owned(),
            ok: true,
            latency_ms: Some(elapsed_ms(started)),
            status: Some(res.status().as_u16()),
            error: None,
            checked_at,
        },
        Ok(res) => MirrorProbeResult {
            id: id.to_owned(),
            ok: false,
            latency_ms: None,
            status: Some(res.status().as_u16()),
            error: Some(format!("HTTP {}", res.status().as_u16())),
            checked_at,
        },
        Err(error) => MirrorProbeResult {
            id: id.to_owned(),
            ok: false,
            latency_ms: None,
            status: error.status().map(|code| code.as_u16()),
            error: Some(if error.is_timeout() { "timeout".to_owned() } else { "unreachable".to_owned() }),
            checked_at,
        },
    }
}

pub(crate) async fn probe_all() -> Result<Vec<MirrorProbeResult>, String> {
    let client = build_probe_client()?;
    let mut targets: Vec<(&'static str, String)> = Vec::with_capacity(1 + MIRROR_PREFIXES.len());
    targets.push((DIRECT, PROBE_TARGET.to_owned()));
    for prefix in MIRROR_PREFIXES {
        targets.push((mirror_name(prefix), format!("{prefix}{PROBE_TARGET}")));
    }
    let tasks: Vec<_> = targets
        .into_iter()
        .map(|(id, url)| {
            let client = client.clone();
            tauri::async_runtime::spawn(probe_one(client, id, url))
        })
        .collect();
    let mut results = Vec::with_capacity(tasks.len());
    for task in tasks {
        if let Ok(result) = task.await {
            results.push(result);
        }
    }
    Ok(results)
}
