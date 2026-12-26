use fuyu_plugin::view::{Button, List, Size, Tone, badge, button, column, empty, input, row, row_item, text};
use fuyu_plugin::{Env, Node};

use crate::model::MAX_CITIES;
use crate::page::{dim, trouble_line};
use crate::say::search_trouble;
use crate::{Act, SEARCH_INPUT, Weather};

pub fn in_page(weather: &Weather, env: &Env) -> Node {
    let head = [Node::from(text(env.t("city.manage")).bold().grow()), button(env.t("city.done")).on(Act::CloseManage).into()];
    column([row(head).gap(Size::S).into(), view(weather, env)]).gap(Size::S).into()
}

pub fn view(weather: &Weather, env: &Env) -> Node {
    let search = &weather.search;
    let is_full = weather.cities.len() >= MAX_CITIES;
    let field = input(SEARCH_INPUT, env.t("city.label"))
        .value(search.text.as_str())
        .placeholder(env.t("city.placeholder"))
        .on(Act::Type)
        .submit(Act::Search);
    let look = button(env.t("city.search"))
        .primary()
        .busy(search.is_busy)
        .disabled(search.text.trim().is_empty())
        .on(Act::Search);
    let locate = button(env.t("city.locate")).icon("map-pin").busy(search.is_locating).on(Act::Locate);
    let mut blocks: Vec<Node> = vec![text(env.t("city.sectionHint")).tone(Tone::Dim).size(Size::S).into()];
    if !is_full {
        blocks.push(row([Node::from(field), look.into(), locate.into()]).gap(Size::S).into());
    }
    let say = |key: &str, tone: Tone| Node::from(text(env.t(key)).tone(tone).size(Size::S));
    if weather.unreadable {
        blocks.push(say("problem.unreadable", Tone::Warn));
    }
    if is_full {
        blocks.push(text(env.tf("city.limit", &[("max", &MAX_CITIES)])).tone(Tone::Warn).size(Size::S).into());
    } else if search.is_locating {
        blocks.push(say("city.locating", Tone::Dim));
    } else if search.could_not_locate {
        blocks.push(say("city.locateFailed", Tone::Dim));
    } else if search.is_busy {
        blocks.push(say("city.searching", Tone::Dim));
    } else if let Some(failures) = &search.problem {
        blocks.push(trouble_line(&search_trouble(failures, env), Tone::Warn));
    } else if search.found.as_ref().is_some_and(Vec::is_empty) {
        blocks.push(say("city.noResults", Tone::Dim));
    } else if search.found.is_none() {
        blocks.push(dim(env.t("city.locateHint")));
    }
    if let Some(found) = search.found.as_ref().filter(|found| !found.is_empty()) {
        let rows = found.iter().map(|city| {
            let is_kept = !weather.sample && weather.cities.iter().any(|known| known.id == city.id);
            let item = row_item(format!("found:{}", city.id), city.name.as_str()).meta(dim(city.detail()));
            if is_kept {
                item.trail(badge(env.t("city.addedTag")))
            } else if is_full {
                item
            } else {
                item.on(Act::Add(Box::new(city.clone())))
            }
        });
        blocks.push(List::of("candidates", rows).name(env.t("city.candidates")).into());
    }
    let has_many = weather.cities.len() > 1;
    let rows = weather.cities.iter().enumerate().map(|(at, city)| {
        let detail = if city.coords().is_none() { env.t("city.unverified").to_owned() } else { city.detail() };
        let mut item = row_item(city.id.as_str(), city.name.as_str()).meta(dim(detail));
        if has_many && at == 0 {
            item = item.trail(badge(env.t("city.primaryTag")).tone(Tone::Accent));
        } else if has_many {
            let name = env.tf("city.setPrimary", &[("city", &city.name)]);
            item = item.trail(Button::icon_only("star", name).ghost().on(Act::Lead(city.id.clone())));
        }
        let name = env.tf("city.remove", &[("city", &city.name)]);
        item.trail(Button::icon_only("x", name).ghost().on(Act::Remove(city.id.clone())))
    });
    let mut none = empty(env.t("page.emptyTitle"));
    if !weather.unreadable && weather.imported {
        none = none.action(button(env.t("page.loadSample")).on(Act::Sample));
    }
    blocks.push(List::of("cities", rows).name(env.t("city.saved")).empty(none).into());
    column(blocks).gap(Size::S).into()
}
