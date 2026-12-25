use fuyu_plugin::view::{Align, EmptyKind, Size, Tone, button, column, empty, metric, row, text};
use fuyu_plugin::{Env, Node};

use crate::civil::weekday_of;
use crate::model::{Problem, whole};
use crate::page::{air_badge, condition_icon, dim};
use crate::say::{Prefs, clock, condition, trouble, view_of};
use crate::{Act, Weather};

pub fn view(weather: &Weather, env: &Env) -> Node {
    let Some(city) = weather.primary() else {
        if weather.is_waiting() {
            return empty(env.t("page.loading")).kind(EmptyKind::Loading).into();
        }
        let pick = button(env.t("page.goSettings")).on(Act::OpenSettings);
        return empty(env.t("page.setupHint")).icon("map-pin").action(pick).into();
    };
    let Some(entry) = weather.entries.get(&city.id) else {
        let failed = weather.problems.get(&city.id).filter(|_| !weather.is_loading(&city.id));
        let Some(problem) = failed else {
            return empty(env.t("page.loading")).kind(EmptyKind::Loading).into();
        };
        let recover = match problem {
            Problem::NoPlace(_) => button(env.t("page.changeCity")).on(Act::OpenSettings),
            Problem::Sources(_) => button(env.t("page.retry")).on(Act::Refresh),
        };
        return empty(trouble(problem, env).short).kind(EmptyKind::Failed).action(recover).into();
    };
    let (prefs, frame) = (Prefs::read(env), env.frame());
    let (is_wide, is_extra, is_tall) = (frame.width >= 200, frame.width >= 340, frame.height >= 190);
    let forecast = view_of(entry, &prefs, env.now_ms() as i64);
    let now = &forecast.current;
    let range = forecast.daily.first().map(|day| format!("{} / {}", prefs.temp(day.min), prefs.temp(day.max))).unwrap_or_default();
    let cond = condition(now.code, !is_wide, env);
    let main = column([
        Node::from(text(city.name.as_str()).bold().size(Size::S).lines(1)),
        row([
            condition_icon(now.code, now.day, if is_wide { Size::L } else { Size::M }, env),
            metric(prefs.temp(now.temp)).size(Size::L).into(),
        ])
        .gap(Size::Xs)
        .align(Align::Center)
        .into(),
        row([text(cond).size(Size::Xs).into(), dim(range)]).gap(Size::Xs).wrap().into(),
    ])
    .gap(Size::Xs)
    .grow();
    let mut parts = vec![Node::from(main)];
    let air = entry.aqi.filter(|_| prefs.air).map(|aqi| air_badge(aqi, env));
    if !is_tall && is_extra && !forecast.hourly.is_empty() {
        let hours = forecast.hourly.iter().take(4).map(|hour| {
            let cell = [
                dim(clock(&hour.time, &prefs, env)),
                condition_icon(hour.code, hour.day, Size::S, env),
                text(prefs.temp(hour.temp)).size(Size::Xs).into(),
            ];
            column(cell).gap(Size::Xs).align(Align::Center)
        });
        parts.push(row(hours).gap(Size::S).align(Align::Center).into());
    } else if !is_tall && is_wide {
        let mut side = Vec::new();
        if prefs.feels {
            side.push(dim(format!("{} {}", env.t("stat.feels"), prefs.temp(now.feels))));
        }
        if let Some(hour) = forecast.hourly.first().filter(|_| prefs.pop) {
            side.push(dim(format!("{} {}%", env.t("stat.pop"), whole(hour.pop))));
        }
        side.extend(air);
        parts.push(column(side).gap(Size::Xs).into());
    } else if is_tall {
        parts.extend(air);
        let most = (frame.height.saturating_sub(114) / 23).max(2) as usize;
        let days = forecast.daily.iter().take(most).enumerate().map(|(at, day)| {
            let name = match weekday_of(&day.date) {
                Some(weekday) if at > 0 => env.t(&format!("weekday.d{weekday}")).to_owned(),
                _ => env.t("page.today").to_owned(),
            };
            let line = [
                Node::from(text(name).size(Size::Xs).grow()),
                condition_icon(day.code, 1, Size::S, env),
                text(prefs.temp(day.min)).tone(Tone::Dim).size(Size::Xs).into(),
                text(prefs.temp(day.max)).size(Size::Xs).into(),
            ];
            row(line).gap(Size::S).align(Align::Center)
        });
        parts.push(column(days).gap(Size::Xs).into());
    }
    let whole = if is_tall { column(parts) } else { row(parts) };
    whole.gap(Size::S).grow().on(Act::OpenPage, city.name.as_str()).into()
}
