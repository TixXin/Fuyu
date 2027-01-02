use fuyu_plugin::view::{
    Amount, Button, Clock, Input, List, Row, Size, Tone, button, column, empty, icon, input, progress, row, row_item, text, time_text,
};
use fuyu_plugin::{Env, Node};

use crate::model::{Kind, PRESET_MINUTES, Timer, clock_text};
use crate::{Act, Timers};

pub const NEW_INPUT: &str = "new";

pub fn page(timers: &Timers, env: &Env) -> Node {
    let mut blocks: Vec<Node> = vec![start_row(env).into(), presets(env, &PRESET_MINUTES).into()];
    if !timers.recents.is_empty() {
        let mut recent = presets(env, &timers.recents);
        recent.children.insert(0, text(env.t("page.recent")).tone(Tone::Dim).into());
        blocks.push(recent.into());
    }
    if !timers.problem.is_empty() {
        blocks.push(text(timers.problem.as_str()).tone(Tone::Warn).into());
    }
    let mut ordered: Vec<&Timer> = timers.timers.iter().collect();
    ordered.sort_by_key(|timer| !timer.ringing);
    let rows = ordered.into_iter().map(|timer| line(timer, env));
    blocks.push(List::of("timers", rows).empty(empty(env.t("page.empty"))).into());
    column(blocks).gap(Size::M).into()
}

fn start_row(env: &Env) -> fuyu_plugin::view::Stack {
    let field: Input = input(NEW_INPUT, env.t("page.input")).placeholder(env.t("page.hint")).autofocus().submit(Act::Type);
    row([Node::from(field), button(env.t("page.stopwatch")).icon("timer").on(Act::Stopwatch).into()])
}

fn presets(env: &Env, minutes: &[u64]) -> fuyu_plugin::view::Stack {
    row(minutes.iter().map(|n| button(env.tf("preset.minutes", &[("n", n)])).on(Act::Start(n * 60_000)))).wrap()
}

fn line(timer: &Timer, env: &Env) -> Row {
    let now = env.now_ms();
    let left = timer.remaining(now);
    let (title, clock, lead): (String, Clock, Node) = match timer.kind {
        Kind::Countdown => {
            let title = env.tf("row.countdown", &[("length", &clock_text(timer.duration_ms))]);
            let amount = match timer.running_since {
                Some(since) => Amount::span(since.saturating_sub(timer.elapsed_ms), since + timer.duration_ms - timer.elapsed_ms),
                None => Amount::Value(timer.elapsed_ms as f64 / timer.duration_ms.max(1) as f64),
            };
            let clock = match timer.running_since {
                Some(_) => Clock::Countdown(now + left),
                None => Clock::Held(left),
            };
            let ring = progress(title.clone(), amount).ring().size(Size::S);
            (title, clock, ring.into())
        }
        Kind::Stopwatch => {
            let clock = match timer.running_since {
                Some(_) => Clock::Elapsed(now.saturating_sub(timer.elapsed(now))),
                None => Clock::Held(timer.elapsed_ms),
            };
            (env.t("row.stopwatch").to_owned(), clock, icon("timer").into())
        }
    };
    let mut item = row_item(timer.id.as_str(), title).lead(lead);
    let id = || timer.id.clone();
    if timer.ringing {
        return item
            .meta(text(env.t("row.over")).tone(Tone::Warn).bold())
            .trail(button(env.t("row.more")).on(Act::Extend(id())))
            .trail(button(env.t("row.done")).primary().on(Act::Remove(id())));
    }
    item = item.meta(time_text(clock).size(Size::L));
    let toggle = match timer.running_since {
        Some(_) => Button::icon_only("pause", env.t("row.pause")).on(Act::Pause(id())),
        None => Button::icon_only("play", env.t("row.resume")).on(Act::Resume(id())),
    };
    item = item.trail(toggle).trail(Button::icon_only("x", env.t("row.remove")).on(Act::Remove(id())));
    if timer.kind == Kind::Countdown {
        item = item.keeps(2).button(Button::icon_only("plus", env.t("row.more")).on(Act::Extend(id())));
    }
    item
}
