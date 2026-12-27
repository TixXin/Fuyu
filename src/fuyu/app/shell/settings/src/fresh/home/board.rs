use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use app_kernel::Status;
use app_kit::{
    Lang, Opt, Size, Theme, Tone,
    group_order::OrderSpec, icon::Icon, list::Row,
};
use app_shell_core::bar::items::{Offered, Placement, Zone};
use app_shell_ui::{BarFrame, BarLayout, Island};
use fuyu_api::{PluginRuntime, Words};
use gpui::{Context, IntoElement, SharedString};

use super::FreshSettings;
use crate::{Facts, Offer, Word, spec::said};

const ZONES: [(Zone, &str, Word); 3] = [
    (Zone::Left, "left", Word::BarLeft),
    (Zone::Center, "center", Word::BarCenter),
    (Zone::Right, "right", Word::BarRight),
];

pub(super) fn zone(key: &str) -> Option<Zone> {
    ZONES.iter().find(|z| z.1 == key).map(|z| z.0)
}

pub(super) fn heading(zone: Zone) -> Word {
    match zone {
        Zone::Left => Word::BarLeft,
        Zone::Center => Word::BarCenter,
        Zone::Right => Word::BarRight,
    }
}

#[derive(Default, PartialEq)]
pub(super) struct Board {
    pub saved: Vec<Placement>,
    pub originals: Vec<Offered>,
    pub automatic: Vec<Offered>,
    pub offered: Vec<Offered>,
    pub items: Vec<Placement>,
    origins: HashMap<String, Origin>,
    pub invalid: bool,
}

#[derive(PartialEq)]
struct Origin {
    offer: Option<Offer>,
    plugin: Option<(PluginRuntime, Words)>,
    lock: Option<Word>,
}

fn plugin(id: &str) -> &str {
    id.split_once('#').map_or(id, |(plugin, _)| plugin)
}

fn unique<'a>(mut keys: impl Iterator<Item = &'a str>) -> bool {
    let mut ids = HashSet::new();
    keys.all(|id| !id.trim().is_empty() && ids.insert(id))
}

impl Board {
    pub fn new(layout: Option<BarLayout>, saved: &[Placement], island: Option<&Island>, facts: &Facts) -> Self {
        let saved = saved.to_vec();
        let (offered, items) = match layout {
            Some(layout) => (layout.offered, layout.items),
            None => (Vec::new(), saved.clone()),
        };
        let invalid = !unique(items.iter().map(|i| i.id.as_str()))
            || !unique(offered.iter().map(|i| i.id.as_str()))
            || !unique(facts.bar.iter().map(|i| i.key.as_str()));
        let mut origins = HashMap::new();
        for item in &items {
            let id = &item.id;
            let offer = facts.bar.iter().find(|o| o.key == *id).cloned();
            let card = facts.card(plugin(id));
            let lock = match card.map(|c| &c.status) {
                Some(Status::Off { .. }) => Some(Word::BarDisabled),
                Some(Status::Broken { .. }) => Some(Word::PluginFailed),
                None if offer.is_none() => Some(Word::BarMissing),
                _ if offer.is_none() || !offered.iter().any(|o| o.id == *id) => Some(Word::BarAway),
                _ => None,
            };
            let plugin = card.map(|c| (c.runtime, c.title.clone()));
            origins.insert(id.clone(), Origin { offer, plugin, lock });
        }
        let originals = island.map(Island::bar_originals).unwrap_or_default();
        let automatic = island.map(|island| island.bar_offers_for(&[])).unwrap_or_default();
        Self { saved, items, originals, automatic, offered, origins, invalid }
    }

    pub fn editable(&self, id: &str) -> bool {
        !self.invalid && self.origins.get(id).is_some_and(|o| o.lock.is_none())
    }

    pub fn title(&self, id: &str, lang: Lang) -> SharedString {
        self.origins.get(id).and_then(|o| o.offer.as_ref())
            .map(|o| said(&o.title, lang)).filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.into())
    }

    pub fn source(&self, item: &Placement, measured: Option<&BarFrame>, lang: Lang) -> String {
        let id = &item.id;
        let origin = &self.origins[id];
        let mut parts = Vec::new();
        if let Some(reason) = origin.lock {
            parts.push(reason.text(lang).to_owned());
        }
        let state = if item.hidden {
            Some(Word::BarHidden)
        } else if item.in_more {
            Some(Word::BarMore)
        } else {
            measured.and_then(|frame| temporary(item, frame))
        };
        if let Some(state) = state {
            parts.push(state.text(lang).to_owned());
        }
        if let Some((runtime, _)) = origin.plugin {
            parts.push(Word::runtime(runtime).text(lang).to_owned());
        }
        let from = origin.offer.as_ref().map(|o| &o.from)
            .or_else(|| origin.plugin.as_ref().map(|(_, name)| name));
        if let Some(from) = from {
            let name = said(from, lang);
            if !name.is_empty() && name != self.title(id, lang) {
                parts.push(name.to_string());
            }
        }
        let title = self.title(id, lang);
        let mut same_name = self.origins.iter().filter(|(key, _)| *key != id && self.title(key, lang) == title);
        let runtime = origin.plugin.as_ref().map(|p| p.0);
        if same_name.clone().any(|(_, other)| other.plugin.as_ref().map(|p| p.0) == runtime) {
            parts.insert(0, id.clone());
        } else if same_name.next().is_some() && let Some(runtime) = runtime {
            let name = Word::runtime(runtime).text(lang);
            parts.retain(|part| part != name);
            parts.insert(0, name.to_owned());
        } else if origin.offer.is_some() && origin.plugin.is_none() {
            parts.push(id.clone());
        }
        parts.join(" · ")
    }

    pub fn hint(&self, has_island: bool, is_open: bool, measured: bool) -> Option<Word> {
        if !has_island {
            return Some(if self.saved.is_empty() { Word::BarNoPreview } else { Word::BarNoIsland });
        }
        if self.items.is_empty() {
            return None;
        }
        if self.offered.is_empty() || self.items.iter().all(|item| !self.editable(&item.id)) {
            return Some(Word::BarWaiting);
        }
        if self.items.iter().filter(|item| self.editable(&item.id)).all(|item| item.hidden) {
            return Some(Word::BarAllHidden);
        }
        if is_open {
            return Some(Word::BarExpanded);
        }
        (!measured).then_some(Word::BarMeasuring)
    }
}

fn temporary(item: &Placement, frame: &BarFrame) -> Option<Word> {
    let has = |ids: &[SharedString]| ids.iter().any(|id| id.as_ref() == item.id);
    if has(&frame.more) {
        return Some(Word::BarOverflow);
    }
    if item.zone != Zone::Center || frame.vertical {
        return None;
    }
    let notch = frame.notch.is_some() && frame.notch_space > 0.0;
    if has(&frame.left) {
        Some(if notch { Word::BarNotchLeft } else { Word::BarTemporarilyLeft })
    } else if has(&frame.right) {
        Some(if notch { Word::BarNotchRight } else { Word::BarTemporarilyRight })
    } else {
        None
    }
}

impl FreshSettings {
    pub(super) fn order_spec(&self, cx: &Context<Self>) -> OrderSpec {
        let lang = Theme::of(cx).lang;
        let stage = &self.stage;
        let board = &stage.board;
        let mut spec = OrderSpec::new(Word::BarItems.shared(lang));
        spec.scroll = Some(self.scroll.clone());
        spec.disabled = stage.unreadable || !board.items.iter().any(|i| board.editable(&i.id));
        spec.empty_reason = if self.known.facts.bar.is_empty() { Word::BarEmpty } else { Word::BarInactive }.shared(lang);
        if board.invalid {
            spec.empty_reason = Word::BarUnavailable.shared(lang);
            return spec;
        }
        let items = stage.pending.as_ref().map_or(board.items.as_slice(), |pending| pending.items.as_slice());
        for (zone, key, heading) in ZONES {
            let mut rows = Vec::new();
            for item in items.iter().filter(|i| i.zone == zone) {
                let id = SharedString::from(item.id.clone());
                if stage.busy || !board.editable(&id) {
                    spec.locked.insert(id.clone());
                }
                let source = board.source(item, stage.measured.as_ref(), lang);
                spec.sources.insert(id.clone(), source.into());
                let mut row = Row::new(id.clone(), board.title(&id, lang));
                if let Some(icon) = self.known.facts.card(plugin(&id)).and_then(|c| c.icon.clone()) {
                    row.lead = Some(Rc::new(move |_, _| {
                        Icon::new(icon.clone()).size(Size::S).paint(Tone::Accent).into_any_element()
                    }));
                }
                rows.push(row);
            }
            spec = spec.group(key, heading.shared(lang), rows);
        }
        spec.actions = [
            ("auto", Word::BarAuto, "rotate-ccw"),
            ("show", Word::BarShow, "eye"),
            ("more", Word::BarKeepMore, "list-collapse"),
            ("hide", Word::BarHide, "eye-off"),
            ("details", Word::BarDetails, "info"),
        ].map(|(id, word, icon)| Opt::new(id, word.shared(lang)).icon(icon.into())).into();
        let this = cx.weak_entity();
        let revision = stage.revision;
        spec.on_action = Some(Rc::new(move |(id, action), window, cx| {
            let _ = this.update(cx, |this, cx| {
                if revision == this.stage.revision {
                    this.bar_action(&id, &action, window, cx);
                }
            });
        }));
        spec
    }
}
