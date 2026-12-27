use std::future::Future;

use fuyu_libs_edits::json;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{Fs, Remove, Step};
use serde_json::Value;

use super::{Plan, inspect, left, planned};
use crate::files::{CHANGED, Found, RETRIES, edit, read, set_aside, undo};

fn cut((under, words): (Vec<String>, String)) -> Step {
    Step::CutItems { under, words }
}

/// What the file says about the hooks. The plan is asked for only when there is a file to read.
pub async fn check(fs: &dyn Fs, path: &str, plan: impl Future<Output = Result<Plan, String>>) -> Found {
    let content = match read(fs, path).await {
        Ok(Some(content)) => content,
        Ok(None) => return Found::Missing,
        Err(_) => return Found::Broken,
    };
    match plan.await {
        Ok(plan) => inspect(&content, &plan),
        Err(_) => Found::Broken,
    }
}

/// Writes the hooks of the plan, taking out what an old Fuyu left. Returns the old entries.
pub async fn install(fs: &dyn Fs, path: &str, plan: &Plan) -> Result<Vec<String>, String> {
    let mut tries = 0;
    loop {
        match install_once(fs, path, plan).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

async fn install_once(fs: &dyn Fs, path: &str, plan: &Plan) -> Result<Vec<String>, String> {
    let original = read(fs, path).await?.unwrap_or_default();
    let installed = planned(&original, plan)?;
    if plan.wanted.is_empty() && installed.replaced.is_empty() {
        return Ok(Vec::new());
    }
    let mut back: Vec<Step> = plan.cuts().into_iter().map(cut).collect();
    back.extend(installed.added.iter().map(|key| Step::PutKey { at: vec![(*key).to_owned()] }));
    let taken: Vec<String> = installed.replaced.iter().map(|(_, entry)| entry.clone()).collect();
    for (event, entry) in installed.replaced {
        let item: Value = serde_json::from_str(&entry).map_err(|error| error.to_string())?;
        back.push(Step::PutItem { under: plan.list(&event), item });
    }
    if !taken.is_empty() {
        set_aside(fs, path, &original).await?;
    }
    edit(fs, path, original, installed.content, back).await?;
    Ok(taken)
}

/// Takes the hooks of the plan out again, giving back the old ones.
pub async fn uninstall(fs: &dyn Fs, path: &str, plan: &Plan) -> Result<(), String> {
    let mut tries = 0;
    loop {
        match uninstall_once(fs, path, plan).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

async fn uninstall_once(fs: &dyn Fs, path: &str, plan: &Plan) -> Result<(), String> {
    undo(fs, path).await?;
    let Some(original) = read(fs, path).await? else { return Ok(()) };
    let mut content = original.clone();
    let left = left(&content, plan)?;
    if left.is_empty() {
        return Ok(());
    }
    for (under, command) in &left {
        let under: Vec<&str> = under.iter().map(String::as_str).collect();
        content = json::cut(&content, &under, command).map_err(|error| error.to_string())?;
    }
    edit(fs, path, original, content, left.into_iter().map(cut).collect()).await?;
    undo(fs, path).await?;
    let now = read(fs, path).await?.unwrap_or_default();
    if serde_json::from_str::<Value>(now.trim_start_matches('\u{feff}')).is_ok_and(|now| now == Value::Object(Default::default())) {
        let gone = Remove::new(path.to_owned()).with_recursive(false).with_permanent(false);
        fs.remove(Caller::default(), gone).await.map_err(|failure| failure.to_string())?;
    }
    Ok(())
}
