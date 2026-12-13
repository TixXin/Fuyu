use fuyu_base::{fs_write, user_error::UserError};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct VerificationMetadata {
    pub app_version: String,
    pub app_identifier: String,
    pub native_app_data_directory: Option<PathBuf>,
}

pub struct VerificationProbes {
    pub read_qq: Box<dyn Fn() -> Result<Value, String> + Send>,
    pub read_wechat: Box<dyn Fn() -> Result<Value, String> + Send>,
    pub window_visible: Box<dyn Fn() -> bool + Send>,
}

pub fn verification_identifier() -> Option<String> {
    if std::env::var("FUYU_VERIFY_NOTIFICATIONS").as_deref() != Ok("1") {
        return None;
    }
    let run_id = std::env::var("FUYU_NOTIFICATION_VERIFICATION_ID").ok()?;
    if run_id.len() != 32 || !run_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("com.tixxin.fuyu.verification.{run_id}"))
}

pub fn start_with(meta: VerificationMetadata, probes: VerificationProbes) -> Result<(), UserError> {
    if std::env::var("FUYU_VERIFY_NOTIFICATIONS").as_deref() != Ok("1") {
        return Ok(());
    }
    let identifier = verification_identifier().ok_or_else(|| {
        UserError::new(
            "notificationVerify.badId",
            "Notification verification requires an isolated 32-digit hex run ID.",
        )
    })?;
    if meta.app_identifier != identifier {
        return Err(UserError::new(
            "notificationVerify.unisolated",
            "Notification verification did not isolate the app data folder.",
        ));
    }
    let internal = |error: &dyn std::fmt::Display| {
        UserError::new("internal", "Something went wrong inside the island.").detail(error)
    };
    let run_id =
        std::env::var("FUYU_NOTIFICATION_VERIFICATION_ID").map_err(|error| internal(&error))?;
    let seconds = std::env::var("FUYU_VERIFY_NOTIFICATION_SECONDS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(180)
        .clamp(10, 300);
    let started_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| internal(&error))?
        .as_millis();
    let directory = std::env::temp_dir().join("Fuyu-notification-verification");
    fs::create_dir_all(&directory).map_err(|error| internal(&error))?;
    let path = directory.join(format!("{run_id}.json"));
    thread::Builder::new()
        .name("notification-diagnostics".into())
        .spawn(move || {
            let start = Instant::now();
            let mut history: Vec<Value> = Vec::new();
            let mut previous = Value::Null;
            let mut qq_arrival = false;
            let mut wechat_attention = false;
            loop {
                let qq = (probes.read_qq)().unwrap_or_else(|error| json!({"error": error}));
                let wechat =
                    (probes.read_wechat)().unwrap_or_else(|error| json!({"error": error}));
                qq_arrival |= qq["itemCount"].as_u64().unwrap_or(0) > 0;
                wechat_attention |= wechat["lastAttentionAt"].as_u64().is_some();
                let current = json!({"qq": qq, "wechat": wechat});
                if current != previous {
                    history.push(json!({"elapsedMs": start.elapsed().as_millis(), "state": current}));
                    previous = current.clone();
                }
                let completed = start.elapsed() >= Duration::from_secs(seconds);
                let report = json!({
                    "schemaVersion": 1,
                    "pid": std::process::id(),
                    "appVersion": meta.app_version,
                    "verificationRunId": run_id,
                    "appIdentifier": meta.app_identifier,
                    "nativeAppDataDirectory": meta.native_app_data_directory,
                    "executable": std::env::current_exe().ok(),
                    "userDataFolderOverride": std::env::var("WEBVIEW2_USER_DATA_FOLDER").ok(),
                    "startedAtUnixMs": started_at,
                    "elapsedMs": start.elapsed().as_millis(),
                    "completed": completed,
                    "windowVisible": (probes.window_visible)(),
                    "qqArrivalObserved": qq_arrival,
                    "wechatAttentionObserved": wechat_attention,
                    "current": current,
                    "history": history,
                });
                if let Ok(bytes) = serde_json::to_vec_pretty(&report) {
                    if let Err(error) = fs_write::replace_file(&path, &bytes) {
                        eprintln!("failed to write notification verification report: {error}");
                        return;
                    }
                }
                if completed {
                    return;
                }
                thread::sleep(Duration::from_millis(500));
            }
        })
        .map_err(|error| {
            UserError::new(
                "notificationVerify.start",
                "Could not start recording notification verification.",
            )
            .detail(error)
        })?;
    Ok(())
}
