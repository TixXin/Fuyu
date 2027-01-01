use std::sync::Arc;

use fuyu_libs_agents::{Helper, TAIL, folders, lines, look, tail};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const HANDS_OVER: &str = "StructuredOutput";

async fn place(fs: &dyn Fs, record: &str, id: &str) -> Option<String> {
    let folder = format!("{}/subagents", record.strip_suffix(".jsonl")?);
    let name = format!("agent-{}", id.rsplit(':').next()?);
    let direct = format!("{folder}/{name}");
    if look(fs, &[format!("{direct}.jsonl")]).await.first()?.is_some() {
        return Some(direct);
    }
    let runs = folders(fs, &format!("{folder}/workflows")).await;
    let paths: Vec<String> = runs.iter().map(|run| format!("{run}/{name}.jsonl")).collect();
    let at = look(fs, &paths).await.iter().position(Option::is_some)?;
    Some(format!("{}/{name}", runs[at]))
}

fn is_over(text: &str) -> bool {
    let mut over = false;
    let mut tool = String::new();
    for line in lines(text) {
        let message = &line["message"];
        match line["type"].as_str() {
            Some("assistant") => {
                over = message["stop_reason"].as_str().is_some_and(|why| !matches!(why, "tool_use" | "pause_turn"));
                let call = message["content"].as_array().and_then(|parts| parts.iter().rfind(|part| part["type"] == "tool_use"));
                if let Some(name) = call.and_then(|call| call["name"].as_str()) {
                    name.clone_into(&mut tool);
                }
            }
            Some("user") => {
                let result = message["content"].as_array().and_then(|parts| parts.iter().find(|part| part["type"] == "tool_result"));
                over = tool == HANDS_OVER && result.is_some_and(|result| result["is_error"] != true);
            }
            _ => {}
        }
    }
    over
}

pub async fn read(fs: Arc<dyn Fs>, record: String, id: String, ended: bool) -> Option<Helper> {
    let path = place(&*fs, &record, &id).await?;
    let about: Value = tail(&*fs, &format!("{path}.meta.json"), TAIL).await.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let over = ended || about["finished"] == true || tail(&*fs, &format!("{path}.jsonl"), TAIL).await.is_some_and(|text| is_over(&text));
    Some(Helper { title: about["description"].as_str().unwrap_or_default().to_owned(), over })
}
