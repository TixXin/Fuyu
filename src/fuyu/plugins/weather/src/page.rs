use fuyu_plugin::view::{
    Align, Button, ChartKind, EmptyKind, Size, Tab, Tone, badge, button, chart, column, empty, icon, metric, popover, ref_line, row, series,
    table, table_cell, table_column, table_row, tabs, text,
};
use fuyu_plugin::{Env, Node};

use crate::civil::weekday_of;
use crate::model::{Day, Entry, Forecast, Hour, aqi_key, icon_of, uv_key, whole};
use crate::say::{Prefs, Trouble, clock, condition, short_date, trouble, updated, view_of, wind};
use crate::{Act, Weather};

const NARROW: u32 = 520;
const LIKELY: f64 = 30.0;

pub fn dim(words: impl Into<String>) -> Node {
    text(words).tone(Tone::Dim).size(Size::Xs).into()
}

pub fn condition_icon(code: u16, day: u8, size: Size, env: &Env) -> Node {
    let tone = match code {
        0..=2 => Tone::Accent,
        51..=82 | 85 | 86 => Tone::Info,
        95..=99 => Tone::Warn,
        _ => Tone::Dim,
    };
    icon(icon_of(code, day)).size(size).tone(tone).name(condition(code, false, env)).into()
}

pub fn air_badge(aqi: f64, env: &Env) -> Node {
    let tone = match aqi {
        n if n <= 50.0 => Tone::Good,
        n if n <= 100.0 => Tone::Info,
        n if n <= 150.0 => Tone::Warn,
        _ => Tone::Danger,
    };
    badge(format!("{} {} {}", env.t("stat.aqi"), whole(aqi), env.t(aqi_key(aqi)))).tone(tone).into()
}

pub fn trouble_line(said: &Trouble, tone: Tone) -> Node {
    let line = text(said.line.as_str()).tone(tone).size(Size::S);
    if said.details.is_empty() {
        return line.into();
    }
    let details = column(said.details.iter().map(dim)).gap(Size::Xs);
    popover(said.details.join("\n"), line, details).hover().into()
}

fn hour_cell(hour: &Hour, prefs: &Prefs, env: &Env) -> Node {
    let mut cell = vec![
        dim(clock(&hour.time, prefs, env)),
        condition_icon(hour.code, hour.day, Size::S, env),
        text(prefs.temp(hour.temp)).size(Size::S).into(),
    ];
    if prefs.pop && hour.pop >= LIKELY {
        cell.push(text(format!("{}%", whole(hour.pop))).tone(Tone::Info).size(Size::Xs).into());
    }
    column(cell).gap(Size::Xs).align(Align::Center).into()
}

fn day_name(at: usize, day: &Day, env: &Env) -> String {
    match weekday_of(&day.date) {
        _ if at == 0 => env.t("page.today").to_owned(),
        Some(weekday) if at < 7 => env.t(&format!("weekday.d{weekday}")).to_owned(),
        _ => short_date(&day.date),
    }
}

fn days(forecast: &Forecast, prefs: &Prefs, env: &Env) -> Node {
    let title = env.tf("page.daily", &[("n", &forecast.daily.len())]);
    let turned = |celsius: f64| if prefs.fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius };
    let names: Vec<String> = forecast.daily.iter().enumerate().map(|(at, day)| day_name(at, day, env)).collect();
    let now = env.t("page.currentDot");
    let range = chart(title.as_str(), ChartKind::Line)
        .labels(names.iter().map(String::as_str))
        .series(series(env.t("page.high"), forecast.daily.iter().map(|day| turned(day.max))).tone(Tone::Warn))
        .series(series(env.t("page.low"), forecast.daily.iter().map(|day| turned(day.min))).tone(Tone::Info))
        .reference(ref_line(turned(forecast.current.temp), now))
        .no_axes()
        .legend(false)
        .digits(0)
        .unit("°")
        .height(56);
    let day = table_column("day", env.t("page.day")).share(1.2).least(56);
    let mut columns = vec![day, table_column("weather", env.t("page.weather")).share(2.0).least(116)];
    if prefs.pop {
        columns.push(table_column("pop", env.t("stat.pop")).end().least(48));
    }
    columns.extend([("low", "page.low"), ("high", "page.high")].map(|(id, title)| table_column(id, env.t(title)).end().least(44)));
    let rows = forecast.daily.iter().zip(&names).map(|(day, name)| {
        let cond = condition(day.code, false, env);
        let look = row([condition_icon(day.code, 1, Size::S, env), text(cond.as_str()).size(Size::S).lines(1).into()]).gap(Size::Xs);
        let mut cells = vec![table_cell(name.as_str()), table_cell(cond).node(look)];
        if prefs.pop {
            let pop = if day.pop >= LIKELY { format!("{}%", whole(day.pop)) } else { String::new() };
            cells.push(table_cell(pop).tone(Tone::Info));
        }
        cells.extend([table_cell(prefs.temp(day.min)).tone(Tone::Dim), table_cell(prefs.temp(day.max))]);
        table_row(day.date.as_str(), cells)
    });
    let list = table("days", columns).name(title.as_str()).rows(rows);
    column([Node::from(text(title.as_str()).bold().size(Size::S)), range.into(), list.into()]).gap(Size::S).grow().into()
}

fn stats(forecast: &Forecast, prefs: &Prefs, env: &Env) -> Vec<Node> {
    let now = &forecast.current;
    let mut said = Vec::new();
    let mut say = |on: bool, key: &str, value: String| {
        if on {
            said.push(dim(format!("{} {value}", env.t(key))));
        }
    };
    say(prefs.feels, "stat.feels", prefs.temp(now.feels));
    if let Some(hour) = forecast.hourly.first() {
        say(prefs.pop, "stat.pop", format!("{}%", whole(hour.pop)));
    }
    say(prefs.humidity, "stat.humidity", format!("{}%", whole(now.humidity)));
    say(prefs.wind, "stat.wind", wind(now.wind, prefs, env));
    if let Some(today) = forecast.daily.first().filter(|_| prefs.sun_uv) {
        for (key, at) in [("stat.sunrise", &today.sunrise), ("stat.sunset", &today.sunset)] {
            if let Some(at) = at {
                say(true, key, clock(at, prefs, env));
            }
        }
        if let Some(uv) = now.uv.or(today.uv_max) {
            say(true, "stat.uv", format!("{} {}", whole(uv), env.t(uv_key(uv))));
        }
    }
    said
}

fn source_line(entry: &Entry, env: &Env) -> Node {
    let Some(source) = entry.source else { return dim(env.t("page.sourceDefault")) };
    let key = if entry.fell_back { "page.sourceFallback" } else { "page.source" };
    dim(env.tf(key, &[("name", &env.t(source.text_key()))]))
}

fn now_card(entry: &Entry, forecast: &Forecast, prefs: &Prefs, env: &Env) -> Node {
    let now = &forecast.current;
    let mut first = vec![Node::from(text(condition(now.code, false, env)).bold())];
    if let Some(today) = forecast.daily.first() {
        first.push(dim(format!("{} / {}", prefs.temp(today.min), prefs.temp(today.max))));
    }
    if let Some(aqi) = entry.aqi.filter(|_| prefs.air) {
        first.push(air_badge(aqi, env));
    }
    let hero = row([
        condition_icon(now.code, now.day, Size::Xl, env),
        metric(prefs.temp(now.temp)).size(Size::Xl).into(),
        row(first).gap(Size::S).align(Align::Center).wrap().into(),
    ]);
    let mut blocks = vec![Node::from(hero.gap(Size::S).align(Align::Center))];
    let stats = stats(forecast, prefs, env);
    if !stats.is_empty() {
        blocks.push(row(stats).gap(Size::S).wrap().into());
    }
    if !forecast.hourly.is_empty() {
        let hours = forecast.hourly.iter().take(prefs.hours).map(|hour| hour_cell(hour, prefs, env));
        blocks.push(text(env.t("page.hourly")).bold().size(Size::S).into());
        blocks.push(row(hours).gap(Size::M).wrap().into());
    }
    blocks.push(source_line(entry, env));
    column(blocks).card().gap(Size::S).grow().into()
}

fn nothing(weather: &Weather, env: &Env) -> Node {
    if weather.is_waiting() {
        return empty(env.t("page.loading")).kind(EmptyKind::Loading).into();
    }
    let settings = button(env.t("page.goSettings")).primary().on(Act::OpenSettings);
    let hint = empty(env.t("page.emptyTitle")).icon("map-pin").hint(env.t("page.emptyBody")).action(settings);
    let mut blocks = vec![Node::from(hint)];
    if weather.unreadable {
        blocks.push(text(env.t("problem.unreadable")).tone(Tone::Warn).size(Size::S).into());
    } else {
        blocks.push(row([button(env.t("page.loadSample")).on(Act::Sample)]).align(Align::Center).into());
    }
    column(blocks).gap(Size::S).into()
}

pub fn view(weather: &Weather, env: &Env) -> Node {
    let Some(city) = weather.active_city() else { return nothing(weather, env) };
    let prefs = Prefs::read(env);
    let entry = weather.entries.get(&city.id);
    let problem = weather.problems.get(&city.id).map(|problem| trouble(problem, env));
    let is_loading = weather.is_loading(&city.id);
    let mut blocks: Vec<Node> = Vec::new();
    if weather.cities.len() > 1 {
        let tab = |city: &crate::model::City| Tab::new().with_id(city.id.clone()).with_label(city.name.clone());
        let mut strip = tabs(city.id.as_str(), weather.cities.iter().map(tab)).on(Act::Pick);
        strip.name = env.t("city.saved").to_owned();
        blocks.push(strip.into());
    }
    let state = match entry {
        _ if is_loading => env.t("page.loading").to_owned(),
        Some(_) if problem.is_some() => env.t("page.stale").to_owned(),
        Some(entry) => updated(weather.local(entry.fetched_at, env), weather.local(env.now_ms() as i64, env), &prefs, env),
        None => String::new(),
    };
    let refresh = env.t(if is_loading { "page.refreshing" } else { "page.refresh" });
    let head = [
        Node::from(text(city.name.as_str()).bold()),
        text(city.detail()).tone(Tone::Dim).size(Size::Xs).grow().into(),
        dim(state),
        Button::icon_only("refresh-cw", refresh).ghost().busy(is_loading).on(Act::Refresh).into(),
        Button::icon_only("settings", env.t("page.settingsTip")).ghost().on(Act::OpenSettings).into(),
    ];
    blocks.push(row(head).gap(Size::S).align(Align::Center).into());
    if weather.sample {
        let change = button(env.t("page.changeCity")).on(Act::OpenSettings);
        let said = text(env.t("page.sampleNotice")).tone(Tone::Dim).size(Size::S).grow();
        blocks.push(row([Node::from(said), change.into()]).gap(Size::S).align(Align::Center).into());
    }
    blocks.extend(problem.as_ref().map(|said| trouble_line(said, Tone::Warn)));
    match entry {
        Some(entry) => {
            let forecast = view_of(entry, &prefs, env.now_ms() as i64);
            let mut parts = vec![now_card(entry, &forecast, &prefs, env)];
            if !forecast.daily.is_empty() {
                parts.push(days(&forecast, &prefs, env));
            }
            let width = env.frame().width;
            if width > 0 && width <= NARROW {
                blocks.push(column(parts).gap(Size::M).into());
            } else {
                let mut both = row(parts).gap(Size::M).align(Align::Start);
                both.narrow = NARROW;
                blocks.push(both.into());
            }
        }
        None if problem.is_none() => blocks.push(empty(env.t("page.loading")).kind(EmptyKind::Loading).into()),
        None => {}
    }
    column(blocks).gap(Size::S).grow().into()
}
