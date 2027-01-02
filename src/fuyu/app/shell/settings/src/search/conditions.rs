use app_kit::{Lang, form::Section};
use fuyu_api::{Setting, SettingKind};
use gpui::SharedString;

use crate::{Entry, Word, pages::Now, row, spec};

use super::{hits::{Hidden, Hit, Line, translations}, text::{Spells, Text}};

fn needs(title: &str, lang: Lang) -> SharedString {
    format!("{} · {title}", Word::Prerequisite.text(lang)).into()
}

fn unmet_parent<'a>(entry: &'a Entry, conditions: &[fuyu_api::ShowIf]) -> Option<&'a Setting> {
    let parent = conditions.iter().find_map(|condition| {
        let parent = entry.settings.iter().find(|item| item.key == condition.key)?;
        let value = entry.values.get(&parent.key).unwrap_or(&parent.default);
        let visible = fuyu_api::is_wanted(&entry.settings, &parent.key, &|item| {
            entry.values.get(&item.key).unwrap_or(&item.default).clone()
        });
        (!condition.holds(value) || !visible).then_some(parent)
    })?;
    if !spec::shown(parent) || parent.kind == SettingKind::Password {
        return None;
    }
    Some(prerequisite(entry, parent).unwrap_or(parent))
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

pub(super) fn plugins(now: &Now, spells: &Spells) -> Vec<Line> {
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
            let hit = Hit {
                page: crate::pages::PLUGINS,
                plugin: Some(entry.plugin.clone()),
                field: Some(spec::key(&entry.plugin, &parent.key)),
                title: spec::said(title, now.lang),
                help: needs(&spec::said(&parent.title, now.lang), now.lang),
            };
            found.push(Line::new(Text::new(&title.zh, &title.en, &texts, spells), hit, Some(Hidden {
                key: spec::key(&entry.plugin, &setting.key),
                section: spec::said(&entry.title, now.lang),
            })));
        }
        if entry.values.failed {
            continue;
        }
        for block in &entry.values.blocks {
            let Ok(tests) = block.show_if() else { continue };
            if tests.is_empty()
                || tests.iter().any(|t| !entry.settings.iter().any(|s| s.key == t.key && s.kind != SettingKind::Password))
                || fuyu_api::conditions_hold(&entry.settings, &tests, &|s| entry.now(s).clone())
            {
                continue;
            }
            let Some(parent) = unmet_parent(entry, &tests) else { continue };
            let Some(title) = &block.title else { continue };
            let host = spec::declared_block_host(&now.facts.entries, &entry.plugin, &block.id);
            let mut texts = vec![
                entry.plugin.as_str(), entry.title.zh.as_str(), entry.title.en.as_str(), block.id.as_str(),
            ];
            let mut owned = Vec::new();
            if let Some(card) = now.facts.card(&entry.plugin) {
                let label = Word::runtime(card.runtime);
                texts.extend([label.text(Lang::Zh), label.text(Lang::En)]);
            }
            if let Some(host_id) = host.filter(|host_id| *host_id != entry.plugin) {
                texts.push(host_id);
                if let Some(host_entry) = now.facts.entries.iter().find(|e| e.plugin == host_id) {
                    texts.extend([host_entry.title.zh.as_str(), host_entry.title.en.as_str()]);
                }
                if let Some(card) = now.facts.card(host_id) {
                    let label = Word::runtime(card.runtime);
                    texts.extend([label.text(Lang::Zh), label.text(Lang::En)]);
                    for lang in [Lang::Zh, Lang::En] {
                        if let Some(apart) = now.facts.told_apart(card, lang) {
                            owned.push(apart);
                        }
                    }
                }
            }
            if let Some(help) = &block.help {
                texts.extend([help.zh.as_str(), help.en.as_str()]);
            }
            texts.extend(owned.iter().map(AsRef::as_ref));
            let section = host
                .and_then(|host_id| now.facts.entries.iter().find(|e| e.plugin == host_id))
                .map_or_else(|| spec::said(&entry.title, now.lang), |e| spec::said(&e.title, now.lang));
            let hit = Hit {
                page: crate::pages::PLUGINS,
                plugin: Some(entry.plugin.clone()),
                field: Some(spec::key(&entry.plugin, &parent.key)),
                title: spec::said(title, now.lang),
                help: needs(&spec::said(&parent.title, now.lang), now.lang),
            };
            found.push(Line::new(Text::new(&title.zh, &title.en, &texts, spells), hit, Some(Hidden {
                key: spec::key(&entry.plugin, &format!("{}{}", spec::BLOCK, block.id)),
                section,
            })));
        }
    }
    found
}

fn parent(path: &str, now: &Now) -> Option<&'static str> {
    Some(match path {
        "open_delay_ms" | "peek.layout" | "peek.rotates" | "peek.follows_item" | "peek.empty" | "peek.rows" | "peek.arrange" => "trigger",
        "close_delay_ms" => "collapse",
        "shows_name" | "text_align" => "shows_text",
        "bar_width_extra" | "bar_fixed_width" | "bar_strip_percent" => "bar_mode",
        "motion.preset" => "motion.reduced",
        "motion.bounce" | "motion.speed" | "motion.close_speed" | "motion.open_pace" | "motion.close_pace" | "motion.open_bend" | "motion.close_bend" if now.island.motion.reduced => "motion.reduced",
        "motion.bounce" | "motion.speed" | "motion.close_speed" | "motion.open_pace" | "motion.close_pace" | "motion.open_bend" | "motion.close_bend" => "motion.preset",
        "tuck.idle_seconds" | "tuck.waits" | "scenes.tucks_in" => "scenes.when",
        "tuck.lip_width" if now.island.tuck.style == app_shell_core::place::TuckStyle::Hidden => "tuck.style",
        "tuck.lip_width" => "tuck.narrow",
        "tuck.retract_delay_ms" => "tuck.retracts",
        _ => return None,
    })
}

pub(super) fn island(
    page: &'static crate::pages::Page,
    sections: &[Section],
    now: &Now,
    spells: &Spells,
) -> Vec<Line> {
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
        found.push(Line::new(Text::new(zh, en, &[row.help.0, row.help.1], spells), Hit {
            page: page.id,
            plugin: None,
            field: Some(owner.key.clone()),
            title: row::say(row.title, now.lang),
            help: needs(&owner.title, now.lang),
        }, Some(Hidden {
            key: row::key(row.path),
            section: row::say(part.title, now.lang),
        })));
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
    page: &'static crate::pages::Page,
    sections: &[Section],
    now: &Now,
    spells: &Spells,
) -> Vec<Line> {
    let mut found = Vec::new();
    let zh = extra(page, &Now { lang: Lang::Zh, ..*now });
    if zh.is_empty() {
        return found;
    }
    let en = extra(page, &Now { lang: Lang::En, ..*now });
    let fields = sections.iter().flat_map(|section| &section.fields);
    let chinese = zh.iter().flat_map(|section| section.fields.iter().map(move |field| (section, field)));
    let keyed = translations(&en);
    for (section, zh) in chinese {
        let Some(&(same, en)) = keyed.get(&zh.key) else { continue };
        let Some(parent) = depends_on(&zh.key, now) else { continue };
        if fields.clone().any(|field| field.key == zh.key) {
            continue;
        }
        let Some(owner) = fields.clone().find(|field| field.key == parent) else { continue };
        found.push(Line::new(Text::new(&zh.title, &en.title, &[&zh.help, &en.help], spells), Hit {
            page: page.id,
            plugin: None,
            field: Some(owner.key.clone()),
            title: if now.lang == Lang::Zh { zh.title.clone() } else { en.title.clone() },
            help: needs(&owner.title, now.lang),
        }, Some(Hidden {
            key: zh.key.clone(),
            section: if now.lang == Lang::Zh { section.title.clone() } else { same.title.clone() },
        })));
    }
    found
}

pub(crate) fn redirect(key: &str, now: &Now) -> Option<SharedString> {
    if let Some((id, name)) = spec::parts(key) {
        let entry = now.facts.entries.iter().find(|entry| entry.plugin == id)?;
        if let Some(setting) = entry.settings.iter().find(|setting| setting.key == name) {
            if spec::shown(setting) && setting.kind != SettingKind::Password {
                return prerequisite(entry, setting).map(|parent| spec::key(id, &parent.key));
            }
            return None;
        }
        if let Some(block_id) = name.strip_prefix(spec::BLOCK)
            && !entry.values.failed
            && let Some(block) = entry.values.blocks.iter().find(|block| block.id == block_id)
            && let Ok(tests) = block.show_if()
            && !tests.is_empty()
            && tests.iter().all(|t| entry.settings.iter().any(|s| s.key == t.key && s.kind != SettingKind::Password))
        {
            return unmet_parent(entry, &tests).map(|parent| spec::key(id, &parent.key));
        }
        return None;
    }
    if let Some(owner) = depends_on(key, now) {
        return Some(owner.into());
    }
    parent(key.strip_prefix(row::PREFIX).unwrap_or(key), now).map(row::key)
}
