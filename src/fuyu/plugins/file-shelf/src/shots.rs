use std::sync::Arc;

use fuyu_contracts_capture::actions::{Action, Actions, Place, Ran, Run, ScreenshotActionsV1};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_data::fs::{Stat, State};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Output, Run as ImageRun};

use crate::Act;
use crate::item::{Item, key, name, tidy, within};
use crate::services::{Fs, Image};

pub const PLUGIN_ID: &str = "@fuyu/file-shelf";
pub const SHOT_ACTION: &str = "shelf";
pub const SHOTS: &str = "shots";

const ICON: &str = "inbox";
const ORDER: i32 = 20;
const MAX_COPIES: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedShot {
    pub path: String,
    pub origin: String,
    pub size: u64,
    pub remote: bool,
}

pub fn offer(cx: &mut Cx<Act>) {
    let action = Action {
        id: SHOT_ACTION.to_owned(),
        title: cx.t("shot.action").to_owned(),
        icon: ICON.to_owned(),
        order: ORDER,
        places: vec![Place::Card, Place::History],
        ..Action::default()
    };
    let screenshots = cx.service::<ScreenshotActionsV1>();
    cx.run(
        async move { screenshots.set(Caller::default(), Actions { actions: vec![action] }).await },
        Act::ShotOffered,
    );
}

pub fn report(run: u64, problem: Option<String>, message: String, cx: &mut Cx<Act>) {
    let screenshots = cx.service::<ScreenshotActionsV1>();
    let ran = Ran { run, problem, message };
    cx.send(async move { screenshots.ran(Caller::default(), ran).await.map(drop) });
}

pub fn own_shot_name(path: &str, data_dir: &str) -> Option<String> {
    let normalized = path.replace('\\', "/");
    let rest = if let Some(base) = tidy(data_dir) {
        let prefix = format!("{}/{SHOTS}/", base.trim_end_matches('/'));
        let head = normalized.get(..prefix.len())?;
        head.eq_ignore_ascii_case(&prefix).then(|| &normalized[prefix.len()..])?
    } else {
        normalized.strip_prefix(&format!("{SHOTS}/"))?
    };
    let plain = !rest.is_empty() && !rest.contains('/') && rest != "." && rest != "..";
    plain.then(|| rest.to_owned())
}

pub fn own_shot(path: &str, data_dir: &str) -> Option<String> {
    own_shot_name(path, data_dir).map(|file| format!("{SHOTS}/{file}"))
}

pub fn unheld(gone: &[Item], held: &[Item], data_dir: &str) -> Vec<String> {
    let still = |item: &&Item| held.iter().any(|one| key(&one.path) == key(&item.path));
    gone.iter().filter(|item| !still(item)).filter_map(|item| own_shot(&item.path, data_dir)).collect()
}

pub fn numbered_shot(original: &str, attempt: usize) -> String {
    if attempt <= 1 {
        return original.to_owned();
    }
    match original.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() && !ending.is_empty() => format!("{stem}_{attempt}.{ending}"),
        _ => format!("{original}_{attempt}"),
    }
}

pub fn shot_path(data_dir: &str, made_path: Option<&str>, rel: &str) -> String {
    if let Some(path) = made_path.and_then(tidy) {
        return path;
    }
    if let Some(base) = tidy(data_dir) {
        return within(&base, rel);
    }
    rel.to_owned()
}

async fn free_shot(fs: &dyn Fs, base_name: &str, taken: &[String]) -> Result<String, Failure> {
    for attempt in 1..=MAX_COPIES {
        let candidate = numbered_shot(base_name, attempt);
        if taken.iter().any(|known| known.eq_ignore_ascii_case(&candidate)) {
            continue;
        }
        let rel = format!("{SHOTS}/{candidate}");
        let states = fs.stat(Caller::default(), Stat { paths: vec![rel.clone()] }).await?;
        match states.first().map(|status| status.state) {
            Some(State::Present) => continue,
            Some(State::Unreachable) => return Err(Failure::new("unreachable", "the data folder does not answer")),
            _ => return Ok(rel),
        }
    }
    Err(Failure::new(Failure::BAD_PARAMS, "every screenshot name is taken"))
}

pub async fn copy(
    fs: Arc<dyn Fs>,
    image: Arc<dyn Image>,
    run: Run,
    reuse: Option<String>,
    taken: Vec<String>,
    data_dir: String,
) -> Result<CopiedShot, Failure> {
    let origin = tidy(&run.picture.path).ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no screenshot path"))?;
    let source_state = fs.stat(Caller::default(), Stat { paths: vec![origin.clone()] }).await?;
    match source_state.first().map(|status| status.state) {
        Some(State::Present) => {}
        Some(State::Unreachable) => return Err(Failure::new("unreachable", "the screenshot disk does not answer")),
        _ => return Err(Failure::new(Failure::NOT_FOUND, "the screenshot is gone")),
    }
    let rel = match reuse {
        Some(existing) => format!("{SHOTS}/{existing}"),
        None => {
            let base = name(&origin);
            let base = if base.is_empty() || base == "." || base == ".." { "screenshot.png" } else { base };
            free_shot(&*fs, base, &taken).await?
        }
    };
    let request = ImageRun {
        source: Source::Path(origin.clone()),
        steps: Vec::new(),
        format: None,
        quality: None,
        output: Output::File(rel.clone()),
    };
    let made = image.run(Caller::default(), request).await?;
    let path = shot_path(&data_dir, made.path.as_deref(), &rel);
    let kept = fs.stat(Caller::default(), Stat { paths: vec![rel] }).await?;
    let remote = kept.first().is_none_or(|status| status.remote);
    Ok(CopiedShot { path, origin, size: made.size, remote })
}
