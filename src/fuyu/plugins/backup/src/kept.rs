use fuyu_plugin::view::{EmptyKind, List, Node, Size, Tone, button, column, empty, row, row_item, text};
use fuyu_plugin::{Env, Failure};
use serde::Deserialize;
use serde_json::Value;

use crate::model::{display_time, format_bytes};
use crate::{Act, Backup, KEPT_LIST};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Kept {
    pub name: String,
    pub version: String,
    pub made_at: i64,
    pub reason: String,
    pub files: u32,
    pub bytes: u64,
    pub left_out: Vec<String>,
}

pub fn read(list: Value) -> Vec<Kept> {
    serde_json::from_value(list).unwrap_or_default()
}

pub fn why<'a>(failure: &'a Failure, env: &'a Env) -> &'a str {
    match failure.code.as_str() {
        "no-room" => env.t("kept.noRoom"),
        "damaged" => env.t("kept.damaged"),
        "not-found" => env.t("kept.gone"),
        "busy" => env.t("kept.busy"),
        _ => failure.message.as_str(),
    }
}

fn reason<'a>(kept: &Kept, env: &'a Env) -> &'a str {
    match kept.reason.as_str() {
        "asked" => env.t("kept.asked"),
        "before-restore" => env.t("kept.beforeRestore"),
        _ => env.t("kept.update"),
    }
}

fn line(kept: &Kept, is_busy: bool, env: &Env) -> fuyu_plugin::view::Row {
    let offset = (env.local_ms() as i64).saturating_sub(env.now_ms() as i64);
    let time = display_time(kept.made_at.saturating_add(offset).max(0) as u64);
    let size = format_bytes(kept.bytes);
    let mut meta = env.tf("kept.meta", &[("reason", &reason(kept, env)), ("version", &kept.version), ("size", &size)]);
    if !kept.left_out.is_empty() {
        meta.push_str(" · ");
        meta.push_str(&env.tf("snapshots.skipped", &[("count", &kept.left_out.len())]));
    }
    row_item(kept.name.as_str(), time)
        .meta(text(meta).dim().size(Size::S))
        .trail(button(env.t("kept.restore")).busy(is_busy).on(Act::RestoreKept(kept.name.clone())))
}

pub fn view(state: &Backup, env: &Env) -> Vec<Node> {
    let is_busy = state.screen.keeping;
    let make = button(env.t("kept.make")).primary().icon("archive").busy(is_busy).on(Act::MakeKept);
    let card = column([Node::from(text(env.t("kept.hint")).dim().size(Size::S)), row([Node::from(make)]).wrap().into()])
        .gap(Size::S)
        .title(env.t("kept.title"))
        .padded()
        .card();
    let list = match &state.screen.kept {
        None => empty(env.t("kept.reading")).kind(EmptyKind::Loading).into(),
        Some(Err(failure)) => {
            let why = why(failure, env);
            text(env.tf("error.read", &[("why", &why)])).tone(Tone::Danger).into()
        }
        Some(Ok(kept)) if kept.is_empty() => empty(env.t("kept.empty")).hint(env.t("kept.emptyHint")).icon("history").into(),
        Some(Ok(kept)) => List::of(KEPT_LIST, kept.iter().map(|kept| line(kept, is_busy, env))).into(),
    };
    vec![card.into(), list]
}
