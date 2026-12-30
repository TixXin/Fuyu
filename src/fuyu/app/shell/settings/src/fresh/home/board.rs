use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use app_kernel::Status;
use app_kit::{
    Lang, Opt, Size, Theme, Tone,
    group_order::{OrderSpec, Placement as Drop, Tray, TrayKind}, icon::Icon, list::Row,
};
use app_shell_core::bar::items::{Offered, Placement, Zone};
use app_shell_ui::{BarFrame, BarLayout, Island};
use fuyu_api::{PluginRuntime, Words};
use gpui::{Context, IntoElement, SharedString};

use super::FreshSettings;
use crate::{Facts, Offer, Word, spec::said};

const ZONES: [(Zone, &str); 3] = [(Zone::Left, "left"), (Zone::Center, "center"), (Zone::Right, "right")];

pub(super) const MORE: &str = "more";
pub(super) const OFF: &str = "off";

pub(super) fn zone(key: &str) -> Option<Zone> {
    ZONES.iter().find(|z| z.1 == key).map(|z| z.0)
}

pub(super) fn heading(zone: Zone, vertical: bool) -> Word {
    match (zone, vertical) {
        (Zone::Left, false) => Word::BarLeft,
        (Zone::Center, false) => Word::BarCenter,
        (Zone::Right, false) => Word::BarRight,
        (Zone::Left, true) => Word::BarTop,
        (Zone::Center, true) => Word::BarMiddle,
        (Zone::Right, true) => Word::BarBottom,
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

fn own_name(id: &str) -> Option<SharedString> {
    let plugin = plugin(id);
    let name = plugin.rsplit_once('/').map_or(plugin, |(_, name)| name).trim();
    (!name.is_empty()).then(|| name.to_owned().into())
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

    pub fn is_idle(&self, id: &str, offers: &[Offer]) -> bool {
        let is_away = self.origins.get(id).is_none_or(|origin| origin.lock == Some(Word::BarAway));
        is_away && offers.iter().any(|offer| offer.key == id)
    }

    pub fn editable(&self, id: &str) -> bool {
        !self.invalid && self.origins.get(id).is_some_and(|o| o.lock.is_none())
    }

    pub fn title(&self, id: &str, lang: Lang) -> SharedString {
        self.origins.get(id).and_then(|o| o.offer.as_ref())
            .map(|o| said(&o.title, lang)).filter(|name| !name.is_empty())
            .or_else(|| self.origins.get(id).and_then(|o| o.plugin.as_ref()).map(|(_, name)| said(name, lang)).filter(|name| !name.is_empty()))
            .or_else(|| own_name(id)).unwrap_or_else(|| Word::BarGone.shared(lang))
    }

    pub fn is_apart(&self, to: &Drop) -> bool {
        zone(&to.group).is_none() || self.items.iter().any(|item| item.id == to.id.as_ref() && !item.on_bar())
    }

    pub fn placed(&self, to: &Drop) -> Option<Vec<Placement>> {
        if !self.editable(&to.id) {
            return None;
        }
        let mut items = self.items.clone();
        let from = items.iter().position(|item| item.id == to.id.as_ref())?;
        let old = items[from].clone();
        let Some(zone) = zone(&to.group) else {
            items[from].hidden = to.group == OFF;
            items[from].in_more = to.group == MORE;
            return (items[from] != old).then_some(items);
        };
        let mut moved = items.remove(from);
        (moved.zone, moved.hidden, moved.in_more) = (zone, false, false);
        let before = to.before.as_deref().and_then(|id| items.iter().position(|item| item.id == id));
        let last = items.iter().rposition(|item| item.zone == zone).map(|at| at + 1);
        let at = before.or(last).unwrap_or_else(|| match zone {
            Zone::Left => 0,
            Zone::Center => items.iter().position(|item| item.zone == Zone::Right).unwrap_or(items.len()),
            Zone::Right => items.len(),
        });
        items.insert(at, moved);
        Some(items)
    }

    fn note(&self, item: &Placement, measured: Option<&BarFrame>, facts: &Facts, lang: Lang) -> Option<SharedString> {
        let Some(origin) = self.origins.get(&item.id) else {
            return Some(Word::BarMissing.shared(lang));
        };
        if let Some(lock) = origin.lock {
            return Some(lock.shared(lang));
        }
        if item.on_bar() && measured.and_then(|frame| temporary(item, frame)) == Some(Word::BarOverflow) {
            return Some(Word::BarFull.shared(lang));
        }
        self.apart(&item.id, facts, lang)
    }

    fn apart(&self, id: &str, facts: &Facts, lang: Lang) -> Option<SharedString> {
        let title = self.title(id, lang);
        let owner = plugin(id);
        let twins: Vec<_> = self.origins.keys().filter(|other| *other != id && self.title(other, lang) == title).collect();
        if twins.is_empty() {
            return None;
        }
        self.origins[id].plugin.as_ref().map(|(_, from)| said(from, lang)).filter(|from| !from.is_empty() && *from != title)
            .or_else(|| facts.told_apart(facts.card(owner)?, lang))
            .or_else(|| Some(format!("#{}", twins.iter().filter(|other| other.as_str() < id).count() + 1).into()))
    }

    pub fn source(&self, item: &Placement, measured: Option<&BarFrame>, facts: &Facts, lang: Lang) -> String {
        let id = &item.id;
        let Some(origin) = self.origins.get(id) else {
            return Word::BarMissing.text(lang).to_owned();
        };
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
            parts.extend(self.apart(id, facts, lang).map(|apart| apart.to_string()).filter(|apart| !parts.contains(apart)).into_iter().collect::<Vec<_>>());
        } else if same_name.next().is_some() && let Some(runtime) = runtime {
            let name = Word::runtime(runtime).text(lang);
            parts.retain(|part| part != name);
            parts.insert(0, name.to_owned());
        }
        parts.join(" · ")
    }

    pub fn hint(&self, has_island: bool) -> Option<Word> {
        if !has_island {
            return Some(if self.saved.is_empty() { Word::BarNoPreview } else { Word::BarNoIsland });
        }
        if self.items.is_empty() {
            return None;
        }
        None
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
        spec.disabled = stage.unreadable || (stage.idle.is_empty() && !board.items.is_empty() && !board.items.iter().any(|i| board.editable(&i.id)));
        spec.empty_reason = if self.known.facts.bar.is_empty() { Word::BarEmpty } else { Word::BarInactive }.shared(lang);
        if board.invalid {
            spec.empty_reason = Word::BarUnavailable.shared(lang);
            return spec;
        }
        let is_here = stage.island.is_some();
        if is_here && !board.items.iter().any(|item| board.editable(&item.id)) && self.stage.idle.is_empty() {
            let has_plugins = !self.known.facts.cards.is_empty();
            let runs = self.known.facts.cards.iter().any(|card| !matches!(card.status, Status::Off { .. }));
            spec.disabled = stage.unreadable;
            spec.empty_reason = match (has_plugins, runs) {
                (false, _) => Word::BarEmpty,
                (true, false) => Word::BarAllOff,
                (true, true) => Word::BarNoneYet,
            }.shared(lang);
            spec.next = Some(if has_plugins && !runs { self.to_plugins(lang, cx) } else { self.to_market(lang, cx) });
            return spec;
        }
        let items = stage.pending.as_ref().map_or(board.items.as_slice(), |pending| pending.items.as_slice());
        let mut trays: [Vec<Row>; 5] = Default::default();
        for item in items {
            let id = SharedString::from(item.id.clone());
            if is_here && board.is_idle(&item.id, &self.known.facts.bar) {
                continue;
            }
            if stage.busy || !board.editable(&id) {
                spec.locked.insert(id.clone());
                if self.is_missing(item) {
                    spec.loose.insert(id.clone());
                }
            }
            spec.sources.insert(id.clone(), board.source(item, stage.measured.as_ref(), &self.known.facts, lang).into());
            if let Some(note) = board.note(item, stage.measured.as_ref(), &self.known.facts, lang) {
                spec.notes.insert(id.clone(), note);
            }
            let mut row = Row::new(id.clone(), board.title(&id, lang));
            let icon = self.known.facts.card(plugin(&id)).and_then(|card| card.icon.clone()).unwrap_or_else(|| "puzzle".into());
            row.lead = Some(Rc::new(move |_, _| {
                Icon::new(icon.clone()).size(Size::S).paint(Tone::Accent).into_any_element()
            }));
            let at = match item {
                Placement { hidden: true, .. } => 4,
                Placement { in_more: true, .. } => 3,
                Placement { zone: Zone::Left, .. } => 0,
                Placement { zone: Zone::Center, .. } => 1,
                Placement { zone: Zone::Right, .. } => 2,
            };
            trays[at].push(row);
        }
        let take_off = Opt::new("hide", Word::BarTakeOff.shared(lang)).icon("minus".into());
        let put_on = Opt::new("show", Word::BarPutOn.shared(lang)).icon("plus".into());
        let vertical = stage.is_vertical();
        let (sends, icons) = if vertical {
            ([Word::BarToTop, Word::BarToMiddle, Word::BarToBottom], ["arrow-up", "corner-down-right", "arrow-down"])
        } else {
            ([Word::BarToLeft, Word::BarToCenter, Word::BarToRight], ["align-horizontal-justify-start", "align-horizontal-justify-center", "align-horizontal-justify-end"])
        };
        let kinds = [
            ("left", heading(Zone::Left, vertical), TrayKind::Column, Word::BarDropHere, sends[0], icons[0]),
            ("center", heading(Zone::Center, vertical), TrayKind::Column, Word::BarDropHere, sends[1], icons[1]),
            ("right", heading(Zone::Right, vertical), TrayKind::Column, Word::BarDropHere, sends[2], icons[2]),
            (MORE, Word::BarInMore, TrayKind::Line, Word::BarMoreEmpty, Word::BarKeepMore, "list-collapse"),
            (OFF, Word::BarNotOn, TrayKind::Store, Word::BarAllOn, Word::BarTakeOff, "minus"),
        ];
        for ((id, title, kind, empty, send, icon), rows) in kinds.into_iter().zip(trays) {
            if !is_here && kind == TrayKind::Store && rows.is_empty() {
                continue;
            }
            let empty = if is_here { empty } else { Word::BarEmptySpot };
            let quick = Some(if kind == TrayKind::Store { put_on.clone() } else { take_off.clone() });
            let tray = Tray { kind, empty: empty.shared(lang), send: Opt::new(id, send.shared(lang)).icon(icon.into()), quick };
            spec = spec.tray(id, title.shared(lang), rows, tray);
        }
        spec.actions = [
            ("auto", Word::BarAuto, "rotate-ccw"),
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
