use serde::Serialize;
use serde_json::Value;

use super::{redact_secrets, truncate_utf8};

const MULTI_EDIT_GAP: &str = "\n…\n";
const MAX_EDIT_TEXT_BYTES: usize = 2 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ToolEdit {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub old_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub new_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub patch: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ResultDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional, type = "number"))]
    pub exit_code: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional, type = "number"))]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub added: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub removed: Option<u32>,
}

fn capped(text: &str) -> Option<String> {
    let redacted = redact_secrets(text);
    if redacted.is_empty() {
        return None;
    }
    Some(truncate_utf8(&redacted, MAX_EDIT_TEXT_BYTES).0)
}

fn text_of(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.is_empty())
}

pub(crate) fn claude_edit(name: &str, input: &Value) -> Option<ToolEdit> {
    let path = text_of(&input["file_path"])?.to_string();
    let (old_text, new_text) = match name {
        "Edit" => (text_of(&input["old_string"]).and_then(capped), text_of(&input["new_string"]).and_then(capped)),
        "Write" => (None, text_of(&input["content"]).and_then(capped)),
        "MultiEdit" => {
            let edits = input["edits"].as_array()?;
            let join = |key: &str| {
                let parts: Vec<&str> = edits.iter().filter_map(|edit| edit[key].as_str()).collect();
                (!parts.is_empty()).then(|| parts.join(MULTI_EDIT_GAP)).as_deref().and_then(capped)
            };
            (join("old_string"), join("new_string"))
        }
        _ => return None,
    };
    Some(ToolEdit { path, old_text, new_text, patch: None })
}

fn patch_path(patch: &str) -> Option<String> {
    patch.lines().find_map(|line| {
        ["*** Update File: ", "*** Add File: ", "*** Delete File: ", "+++ b/"]
            .iter()
            .find_map(|prefix| line.strip_prefix(prefix))
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty() && path != "/dev/null")
    })
}

pub(crate) fn patch_edit(name: &str, input: &Value) -> Option<ToolEdit> {
    if name != "apply_patch" {
        return None;
    }
    let patch = input.as_str().or_else(|| input["input"].as_str()).or_else(|| input["patch"].as_str())?;
    Some(ToolEdit { path: patch_path(patch)?, old_text: None, new_text: None, patch: capped(patch) })
}

fn count_patch<'a>(lines: impl Iterator<Item = &'a str>) -> (u32, u32) {
    let mut added = 0u32;
    let mut removed = 0u32;
    for line in lines {
        if line.starts_with('+') && !line.starts_with("+++") {
            added = added.saturating_add(1);
        } else if line.starts_with('-') && !line.starts_with("---") {
            removed = removed.saturating_add(1);
        }
    }
    (added, removed)
}

fn exit_code_line(output: &str) -> Option<i64> {
    output.lines().next()?.trim().strip_prefix("Exit code ")?.trim().parse().ok()
}

pub(crate) fn claude_result(result: &Value, is_error: bool, output: &str, started_at: Option<i64>, ended_at: Option<i64>) -> ResultDetail {
    let mut detail = ResultDetail { duration_ms: elapsed(started_at, ended_at), ..ResultDetail::default() };
    if let Some(hunks) = result["structuredPatch"].as_array() {
        let lines = hunks.iter().filter_map(|hunk| hunk["lines"].as_array()).flatten().filter_map(Value::as_str);
        let (added, removed) = count_patch(lines);
        let created = hunks.is_empty() && result["type"].as_str() == Some("create");
        let added = if created { result["content"].as_str().map_or(0, |text| u32::try_from(text.lines().count()).unwrap_or(u32::MAX)) } else { added };
        detail.added = Some(added);
        detail.removed = Some(removed);
    }
    if result.get("stdout").is_some() && result["interrupted"].as_bool() != Some(true) {
        detail.exit_code = if is_error { exit_code_line(output) } else { Some(0) };
    } else if is_error && result.is_string() {
        detail.exit_code = exit_code_line(output);
    }
    detail
}

fn elapsed(started_at: Option<i64>, ended_at: Option<i64>) -> Option<u64> {
    let span = ended_at?.checked_sub(started_at?)?;
    u64::try_from(span).ok()
}

fn duration_ms(value: &Value) -> Option<u64> {
    let secs = value["secs"].as_u64()?;
    let nanos = value["nanos"].as_u64().unwrap_or(0);
    secs.checked_mul(1000)?.checked_add(nanos / 1_000_000)
}

fn codex_command(item: &Value) -> ResultDetail {
    ResultDetail { exit_code: item["exit_code"].as_i64(), duration_ms: duration_ms(&item["duration"]), ..ResultDetail::default() }
}

fn codex_file_change(item: &Value) -> Option<ResultDetail> {
    let changes = item["changes"].as_object()?;
    let diffs: Vec<&str> = changes.values().filter_map(|change| change["unified_diff"].as_str()).collect();
    if diffs.is_empty() {
        return None;
    }
    let (added, removed) = count_patch(diffs.iter().flat_map(|diff| diff.lines()));
    Some(ResultDetail { added: Some(added), removed: Some(removed), ..ResultDetail::default() })
}

pub(crate) fn codex_event(payload: &Value) -> Option<ResultDetail> {
    let item = &payload["item"];
    match (payload["type"].as_str()?, item["type"].as_str().unwrap_or_default()) {
        ("item_completed", "CommandExecution") => Some(codex_command(item)),
        ("item_completed", "FileChange") => codex_file_change(item),
        ("exec_command_end", _) => Some(codex_command(payload)),
        _ => None,
    }
}
