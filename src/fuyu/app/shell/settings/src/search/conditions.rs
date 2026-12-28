use app_kit::{Lang, form::Section};
use fuyu_api::{Setting, SettingKind};
use gpui::SharedString;

use crate::{Entry, Word, pages::Now, row, spec};

use super::hits::{Hidden, Hit, Query, Ranked, translations};

fn needs(title: &str, lang: Lang) -> SharedString {
    format!("{} · {title}", Word::Prerequisite.text(lang)).into()
}

fn prerequisite<'a>(entry: &'a Entry, setting: &'a Setting) -> Option<&'a Setting> {
    let mut current = setting;
    for _ in 0..entry.settings.len() {
        let parents = current.show_if().ok()?;
        let unmet = parents.iter().find_map(|condition| {
            let parent = entry.settings.iter().find(|item| item.key == condition.key)?;
            let value = entry.values.get(&parent.key).unwrap_or(&parent.default);
            let visible = fuyu_api::is_wanted(&entry.settings, &parent.key, &|item| {
                entry.values.get(&item.key).unwrap_or(&item.default).clone()
            });
            (!condition.holds(value) || !visible).then_some(parent)
        });
        let Some(parent) = unmet else {
            return (current.key != setting.key).then_some(current);
        };
        if !spec::shown(parent) || parent.kind == SettingKind::Password {
            return None;
        }
        current = parent;
    }
    None
}

pub(super) fn plugins(query: &mut Query, now: &Now) -> Vec<Ranked> {
    let mut found = Vec::new();
    for entry in &now.facts.entries {
        for setting in &entry.settings {
            if !spec::shown(setting) || setting.kind == SettingKind::Password
                || !setting.extra.contains_key("show_if")
            {
                continue;
            }
            let Some(parent) = prerequisite(entry, setting) else { continue };
            let title = &setting.title;
            let mut texts = vec![
                entry.plugin.as_str(), entry.title.zh.as_str(), entry.title.en.as_str(), setting.key.as_str(),
            ];
            if let Some(card) = now.facts.card(&entry.plugin) {
                let label = Word::runtime(card.runtime);
                texts.extend([label.text(Lang::Zh), label.text(Lang::En)]);
            }
            if let Some(help) = &setting.help {
                texts.extend([help.zh.as_str(), help.en.as_str()]);
            }
            if let Some(rank) = query.rank(&title.zh, &title.en, &texts) {
                let hit = Hit {
                    page: crate::pages::PLUGINS,
                    plugin: Some(entry.plugin.clone()),
                    field: Some(spec::key(&entry.plugin, &parent.key)),
                    title: spec::said(title, now.lang),
                    help: needs(&spec::said(&parent.title, now.lang), now.lang),
                    toggle: None,
                };
                let hidden = query.indexed.then(|| Hidden {
                    key: spec::key(&entry.plugin, &setting.key),
                    section: spec::said(&entry.title, now.lang),
                });
                found.push((rank, hit, hidden));
            }
        }
    }
    found
}

fn parent(path: &str, now: &Now) -> Option<&'static str> {
    Some(match path {
        "open_delay_ms" | "peek.layout" | "peek.rotates" | "peek.follows_item" | "peek.empty" => "trigger",
        "close_delay_ms" => "collapse",
        "shows_name" | "text_align" => "shows_text",
        "bar_width_extra" | "bar_fixed_width" | "bar_strip_percent" => "bar_mode",
        "motion.preset" => "motion.reduced",
        "motion.bounce" | "motion.speed" | "motion.close_speed" | "motion.open_pace" | "motion.close_pace" if now.island.motion.reduced => "motion.reduced",
        "motion.bounce" | "motion.speed" | "motion.close_speed" | "motion.open_pace" | "motion.close_pace" => "motion.preset",
        "motion.open_bend" => "motion.open_pace",
        "motion.close_bend" => "motion.close_pace",
        "tuck.idle_seconds" | "tuck.waits" | "scenes.tucks_in" => "scenes.when",
        "tuck.lip_width" if now.island.tuck.style == app_shell_core::place::TuckStyle::Hidden => "tuck.style",
        "tuck.lip_width" => "tuck.narrow",
        "tuck.retract_delay_ms" => "tuck.retracts",
        _ => return None,
    })
}

pub(super) fn island(
    query: &mut Query,
    page: &'static crate::pages::Page,
    sections: &[Section],
    now: &Now,
) -> Vec<Ranked> {
    let mut found = Vec::new();
    for (part, item) in page.parts.iter().flat_map(|part| part.items.iter().map(move |item| (part, item))) {
        let row::Item::Row(row) = item else { continue };
        let Some(parent) = parent(row.path, now) else { continue };
        let mut fields = sections.iter().flat_map(|section| &section.fields);
        if fields.clone().any(|field| field.key == row::key(row.path)) {
            continue;
        }
        let Some(owner) = fields.find(|field| field.key == row::key(parent)) else { continue };
        let (zh, en) = row.title;
        if let Some(rank) = query.rank(zh, en, &[row.help.0, row.help.1]) {
            let hidden = query.indexed.then(|| Hidden {
                key: row::key(row.path),
                section: row::say(part.title, now.lang),
            });
            found.push((rank, Hit {
                page: page.id,
                plugin: None,
                field: Some(owner.key.clone()),
                title: row::say(row.title, now.lang),
                help: needs(&owner.title, now.lang),
                toggle: None,
            }, hidden));
        }
    }
    found
}

fn extra(page: &'static crate::pages::Page, now: &Now) -> Vec<Section> {
    use app_shell_core::{
        open::collapse::Trigger, pages::start::StartPage, place::TuckStyle, wing::Opens,
    };
    use crate::{ProxyMode, pages::{NETWORK, WINGS}};

    match page.id {
        NETWORK if now.draft.mode != ProxyMode::Manual => {
            let mut draft = now.draft.clone();
            draft.mode = ProxyMode::Manual;
            page.sections(&Now { draft: &draft, ..*now })
        }
        WINGS if !crate::wings::is_on(now.wings) || !now.wings.strip || now.wings.opens != Opens::Hover => {
            let mut wings = now.wings.clone();
            wings.right.on = true;
            wings.strip = true;
            wings.opens = Opens::Hover;
            page.sections(&Now { wings: &wings, ..*now })
        }
        "opening" => {
            let mut island = now.island.clone();
            island.start = StartPage::Fixed;
            island.trigger = Trigger::Preview;
            let mut mac = *now.mac;
            mac.hover_haptic = true;
            page.sections(&Now { island: &island, mac: &mac, ..*now })
        }
        "tuck" if now.island.tuck.style == TuckStyle::Hidden => {
            let mut island = now.island.clone();
            island.tuck.style = TuckStyle::Edge;
            page.sections(&Now { island: &island, ..*now })
        }
        _ => Vec::new(),
    }
}

fn depends_on(key: &str, now: &Now) -> Option<&'static str> {
    Some(match key {
        "island/fixed_page" => "island/start",
        "island/peek_auto_expand_ms" => "island/trigger",
        "mac/hover_haptic_strength" => "mac/hover_haptic",
        "look/idle_dim_seconds" | "look/idle_dim_opacity" => "look/idle_dim",
        "island/tuck.lip_height" | "island/tuck.narrow" => "island/tuck.style",
        "proxy/password" | "proxy/save" => return None,
        key if key.starts_with("proxy/") => "proxy/mode",
        key if !crate::wings::is_on(now.wings)
            && (key.starts_with("wings/") || key.starts_with("island/wing_page/")) => "wings/right.on",
        "wings/hover_delay_ms" | "wings/leave_delay_ms" => "wings/opens",
        "wings/reveals" | "wings/strip_look" | "wings/density" | "wings/gap" => "wings/strip",
        _ => return None,
    })
}

pub(super) fn additional(
    query: &mut Query,
    page: &'static crate::pages::Page,
    sections: &[Section],
    now: &Now,
) -> Vec<Ranked> {
    let mut found = Vec::new();
    let zh = extra(page, &Now { lang: Lang::Zh, ..*now });
    if zh.is_empty() {
        return found;
    }
    let en = extra(page, &Now { lang: Lang::En, ..*now });
    let fields = sections.iter().flat_map(|section| &section.fields);
    let chinese = zh.iter().flat_map(|section| section.fields.iter().map(move |field| (section, field)));
    let mut english = en.iter().flat_map(|section| section.fields.iter().map(move |field| (section, field)));
    let keyed = query.indexed.then(|| translations(&en));
    for (section, zh) in chinese {
        let (same, en) = if let Some(keyed) = &keyed {
            let Some(pair) = keyed.get(&zh.key) else { continue };
            *pair
        } else {
            let Some(pair) = english.next() else { break };
            pair
        };
        let Some(parent) = depends_on(&zh.key, now) else { continue };
        if fields.clone().any(|field| field.key == zh.key) {
            continue;
        }
        let Some(owner) = fields.clone().find(|field| field.key == parent) else { continue };
        if let Some(rank) = query.rank(&zh.title, &en.title, &[&zh.help, &en.help]) {
            let hidden = query.indexed.then(|| Hidden {
                key: zh.key.clone(),
                section: if now.lang == Lang::Zh { section.title.clone() } else { same.title.clone() },
            });
            found.push((rank, Hit {
                page: page.id,
                plugin: None,
                field: Some(owner.key.clone()),
                title: if now.lang == Lang::Zh { zh.title.clone() } else { en.title.clone() },
                help: needs(&owner.title, now.lang),
                toggle: None,
            }, hidden));
        }
    }
    found
}

pub(crate) fn redirect(key: &str, now: &Now) -> Option<SharedString> {
    if let Some((id, name)) = spec::parts(key) {
        let entry = now.facts.entries.iter().find(|entry| entry.plugin == id)?;
        let setting = entry.settings.iter().find(|setting| setting.key == name)?;
        if spec::shown(setting) && setting.kind != SettingKind::Password {
            return prerequisite(entry, setting).map(|parent| spec::key(id, &parent.key));
        }
        return None;
    }
    if let Some(owner) = depends_on(key, now) {
        return Some(owner.into());
    }
    parent(key.strip_prefix(row::PREFIX).unwrap_or(key), now).map(row::key)
}
