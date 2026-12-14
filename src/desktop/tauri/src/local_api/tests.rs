use serde_json::json;

#[test]
fn island_lab_serves_only_dev_island_and_agent_status() {
    use super::lab::lab_call;
    assert_eq!(lab_call("POST", "/v1/dev/island/emit", b"{}").expect("emit").method, "devIsland.emit");
    assert_eq!(lab_call("PUT", "/v1/dev/island/media", r#"{"title":"晴天"}"#.as_bytes()).expect("media").method, "devIsland.media");
    assert_eq!(lab_call("DELETE", "/v1/dev/island/device-use", b"").expect("device-use").method, "devIsland.deviceUse");
    assert_eq!(lab_call("PUT", "/v1/agent-status/lab", br#"{"phase":"running"}"#).expect("status").method, "agentStatus.report");
    assert_eq!(lab_call("GET", "/v1/health", b"").expect("health").method, "health");
    assert_eq!(lab_call("GET", "/v1/todos", b"").map_err(|error| error.status), Err(404));
    assert_eq!(lab_call("POST", "/v1/dev/plugins", br#"{"path":"/tmp"}"#).map_err(|error| error.status), Err(404));
}

#[test]
fn dev_media_and_device_use_params_validate_inputs_and_defaults() {
    use super::dev_island::{parse_device_use, parse_media};

    let parsed = parse_media(&json!({
        "title": "安和桥",
        "artist": "宋冬野",
        "playing": true,
        "positionMs": 12000,
        "durationMs": 248000,
        "lrc": "[00:01.00]让我再看你一遍",
        "translation": "[00:01.00]Let me see you once more"
    }))
    .expect("valid media");
    assert_eq!(parsed.input.title, "安和桥");
    assert_eq!(parsed.input.artist.as_deref(), Some("宋冬野"));
    assert_eq!(parsed.input.position_ms, 12_000);
    assert_eq!(parsed.input.duration_ms, 248_000);
    assert!(parsed.input.playing);
    assert_eq!(
        parsed.lyrics,
        Some(("[00:01.00]让我再看你一遍".to_string(), Some("[00:01.00]Let me see you once more".to_string())))
    );

    assert_eq!(parse_media(&json!({ "title": "   " })).err().map(|error| error.status), Some(400));
    assert_eq!(parse_media(&json!({ "title": "x", "playing": "yes" })).err().map(|error| error.status), Some(400));
    assert_eq!(parse_media(&json!({ "title": "x", "repeatMode": "all" })).err().map(|error| error.status), Some(400));

    let devices = parse_device_use(&json!({ "camera": ["FaceTime"], "microphone": ["Discord", "Zoom"] })).expect("valid devices");
    assert_eq!(devices, (vec!["FaceTime".to_string()], vec!["Discord".to_string(), "Zoom".to_string()]));
    assert_eq!(parse_device_use(&json!({})).expect("defaults"), (Vec::new(), Vec::new()));
    assert_eq!(parse_device_use(&json!({ "camera": "FaceTime" })).err().map(|error| error.status), Some(400));
    assert_eq!(parse_device_use(&json!({ "microphone": [123] })).err().map(|error| error.status), Some(400));
}
