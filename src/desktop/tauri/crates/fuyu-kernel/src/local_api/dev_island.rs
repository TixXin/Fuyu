use serde_json::Value;

use super::routes::{body_object, ApiCall, ApiError};

pub const EMIT: &str = "devIsland.emit";
pub const ACTION: &str = "devIsland.action";
pub const NOTCH: &str = "devIsland.notch";
pub const EDGE: &str = "devIsland.edge";
pub const MEDIA: &str = "devIsland.media";
pub const DEVICE_USE: &str = "devIsland.deviceUse";
pub const WINDOW: &str = "devIsland.window";

pub fn route(method: &str, segments: &[&str], body: &[u8]) -> Option<Result<ApiCall, ApiError>> {
    let call = |name: &'static str, params: Result<Value, ApiError>| {
        params.map(|params| ApiCall { method: name, params, writes: false })
    };
    match (method, segments) {
        ("POST", ["v1", "dev", "island", "emit"]) => Some(call(EMIT, body_object(body))),
        ("POST", ["v1", "dev", "island", "action"]) => Some(call(ACTION, body_object(body))),
        ("PUT", ["v1", "dev", "island", "notch"]) => Some(call(NOTCH, body_object(body))),
        ("DELETE", ["v1", "dev", "island", "notch"]) => Some(call(NOTCH, Ok(Value::Null))),
        ("PUT", ["v1", "dev", "island", "edge"]) => Some(call(EDGE, body_object(body))),
        ("PUT", ["v1", "dev", "island", "media"]) => Some(call(MEDIA, body_object(body))),
        ("DELETE", ["v1", "dev", "island", "media"]) => Some(call(MEDIA, Ok(Value::Null))),
        ("PUT", ["v1", "dev", "island", "device-use"]) => Some(call(DEVICE_USE, body_object(body))),
        ("DELETE", ["v1", "dev", "island", "device-use"]) => Some(call(DEVICE_USE, Ok(Value::Null))),
        ("PUT", ["v1", "dev", "island", "window"]) => Some(call(WINDOW, body_object(body))),
        (_, ["v1", "dev", "island", "emit" | "action" | "notch" | "edge" | "media" | "device-use" | "window"]) => {
            Some(Err(ApiError::new(405, "Method not allowed for this path.")))
        }
        _ => None,
    }
}
