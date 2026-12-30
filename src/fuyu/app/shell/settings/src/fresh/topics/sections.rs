use app_kit::{Lang, Theme, Tone, form::{Control, Field, FormSpec, Section}};
use gpui::SharedString;

use super::{HOME_PAGE, docks};
use crate::{Word, fresh::{FreshSettings, motion, pages, ways}, pages::{self as old, PROVIDERS, SHORTCUTS}};

const MANY: usize = 16;

const ROWS: [&str; 4] = ["desktop/card/", "tray/card/", docks::PREFIX, "island/collapse_by_page."];

fn spread(field: &mut Field) {
    if let Control::Select { options, value, .. } = &field.control {
        field.control = Control::Choice { options: options.clone(), value: value.clone(), cards: false };
    }
}

fn keeps_help(key: &str, island: &app_shell_core::settings::IslandSettings) -> bool {
    key == "island/collapse" && island.collapse == app_shell_core::open::collapse::CollapseMode::Outside
        || key == "island/gestures.double_click" && island.gestures.double_click != app_shell_core::bar::gestures::Gesture::Nothing
        || key.starts_with("island/scenes.apps.action.")
}

impl FreshSettings {
    pub(in crate::fresh) fn topic_sections(&self, lang: Lang) -> Vec<Section> {
        if self.at == pages::HOME {
            if self.side_shown() == app_shell_core::settings::Side::Peek {
                let mut sections = old::find("opening").map(|page| page.sections(&self.known.now(lang))).unwrap_or_default();
                for section in &mut sections {
                    section.fields.retain(|field| field.key.starts_with("island/peek.") || field.key == "island/peek_auto_expand_ms");
                }
                sections.retain(|section| !section.fields.is_empty());
                return sections;
            }
            let mut sections = self.idle_sections(lang);
            sections.extend(self.moved_sections("bar", lang).map(|section| Section { title: Word::BarLooks.shared(lang), ..section }));
            return sections;
        }
        let now = self.known.now(lang);
        let mut sections: Vec<_> = pages::sources(&self.at).iter().filter_map(|id| old::find(id)).flat_map(|page| page.sections(&now)).collect();
        for section in &mut sections {
            section.fields.retain(|field| pages::stays(&self.at, &field.key) && !pages::is_placed_at_home(&field.key) && !Self::is_in_about_head(&field.key) && pages::moved(&field.key).is_none());
        }
        sections.retain(|section| !section.fields.is_empty());
        match self.at.as_ref() {
            pages::BAR | pages::OPEN_PANEL | pages::GLANCE_SIZE => {
                if let Some(first) = sections.first_mut() {
                    first.title = pages::title(&self.at, &[], lang, &self.panels.layout);
                }
            }
            pages::MOTION => sections.iter_mut().flat_map(|section| &mut section.fields).filter(|field| field.key == "island/motion.preset").for_each(spread),
            _ => {}
        }
        match self.at.as_ref() {
            pages::OPEN_PANEL => sections.extend(self.moved_sections(old::LOOK, lang)),
            page if pages::gathers(page) => {
                let from = if page == pages::GESTURES { ["bar", SHORTCUTS, "opening", "tuck"] } else { ["opening", "tuck", "bar", SHORTCUTS] };
                sections = from.into_iter().flat_map(|from| self.moved_sections(from, lang)).collect();
                let name = pages::title(page, &[], lang, &self.panels.layout);
                for section in sections.iter_mut().filter(|section| section.title == name) {
                    section.title = SharedString::default();
                }
            }
            _ => {}
        }
        sections.retain(|section| !section.fields.is_empty());
        if self.at == PROVIDERS && !sections.is_empty() && !self.known.facts.hooks.iter().any(|hook| hook.able.len() > 1) {
            let none = Control::Status { text: Word::DefaultsNone.shared(lang), tone: Tone::Dim };
            sections.push(Section {
                fields: vec![
                    Field::new("defaults/none", crate::spec::text(lang, "审批接管", "Approval handlers"), none)
                        .help(crate::spec::text(lang, "多个插件支持同一 AI 的审批时，在这里挑一个", "When multiple plugins handle approvals for the same AI, choose one here")),
                ],
                ..Section::default()
            });
        }
        if pages::is_tab(&self.at) {
            for section in &mut sections {
                section.hint = SharedString::default();
                for field in &mut section.fields {
                    if !keeps_help(&field.key, &self.known.island) {
                        field.help = SharedString::default();
                    }
                }
            }
        }
        for section in &mut sections {
            self.tidy_plugins(section, lang);
        }
        if self.at == old::WINGS && !crate::wings::is_on(&self.known.wings) && let Some(section) = sections.first_mut() {
            section.hint = Word::WingsOffHint.text(lang).replace("{}", &self.known.facts.pages.len().to_string()).into();
        }
        if self.at == crate::fresh::open_apps::PAGE {
            self.offer_apps(&mut sections, lang);
        }
        if pages::is_shortcuts(&self.at) {
            let is_habit = |section: &Section| section.fields.iter().all(|field| matches!(field.control, app_kit::form::Control::Toggle(_)));
            for section in sections.iter_mut().filter(|section| is_habit(section)) {
                section.title = Word::KeysArrows.shared(lang);
            }
            sections.sort_by_key(is_habit);
            self.known.lock_keys(sections.iter_mut().flat_map(|section| &mut section.fields), lang);
        }
        sections
    }

    fn moved_sections(&self, from: &str, lang: Lang) -> impl Iterator<Item = Section> + use<'_> {
        let made = old::find(from).map(|page| page.sections(&self.known.now(lang))).unwrap_or_default();
        made.into_iter().filter_map(|mut section| {
            section.fields.retain(|field| pages::moved(&field.key) == Some(self.at.as_ref()) || pages::card_of(&self.at) == Some(field.key.as_ref()));
            (!section.fields.is_empty()).then_some(section)
        })
    }

    fn tidy_plugins(&self, section: &mut Section, lang: Lang) {
        let place = |field: &app_kit::form::Field| ROWS.iter().find_map(|rows| field.key.strip_prefix(rows)).map(str::to_owned);
        if section.fields.is_empty() || !section.fields.iter().all(|field| place(field).is_some()) {
            return;
        }
        section.fields.sort_by_cached_key(|field| {
            let home = match field.key.strip_prefix(docks::PREFIX) {
                Some(page) => page == HOME_PAGE,
                None => field.key.ends_with(HOME_PAGE),
            };
            (!home, self.spelling.order(&field.title, lang))
        });
        let facts = &self.known.facts;
        for field in &mut section.fields {
            if docks::handles(&field.key) {
                field.title = docks::label(facts, &field.key, &field.title, lang);
                continue;
            }
            let owner = place(field).map(|key| facts.owner(&key)).unwrap_or_default();
            if field.help.is_empty() && let Some(apart) = facts.card(&owner).and_then(|card| facts.told_apart(card, lang)) {
                field.help = apart;
            }
        }
    }

    pub(in crate::fresh) fn topic_spec(&self, theme: &Theme) -> Option<FormSpec> {
        let lang = theme.lang;
        if pages::sources(&self.at).is_empty() && !pages::gathers(&self.at) {
            return None;
        }
        let mut sections = self.topic_sections(lang);
        if pages::has_ways(&self.at) {
            for section in &mut sections {
                section.fields.retain(|field| !pages::is_card(&field.key));
            }
            ways::exceptions(&mut sections, self.known.island.collapse, lang);
            sections.retain(|section| !section.fields.is_empty());
        }
        if self.at == pages::MOTION {
            motion::beside_cards(&mut sections, self.curves_open, theme, self.known.island.motion);
        }
        if self.at == pages::GESTURES {
            self.bind_gestures(&mut sections, lang);
        } else if self.at == old::WINGS {
            self.bind_docks(&mut sections, lang);
        }
        let grows = matches!(self.at.as_ref(), old::DESKTOP | old::WINGS | old::TRAY);
        let rows: usize = sections.iter().map(|section| section.fields.len()).sum();
        Some(FormSpec {
            name: pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout),
            sections,
            search: self.at == pages::PLUGIN_KEYS || grows && rows > if self.at == old::TRAY { MANY / 2 } else { MANY },
        })
    }
}
