use app_kit::{
    Lang, Size, Tone,
    badge::{Badge, BadgeKind},
    button::Button,
    entry::{Entry, Shape},
    icon::{Icon, IconSource},
    stack::Stack,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window,
    div, prelude::FluentBuilder,
};

use super::{FreshSettings, Room, switch::Switch, views::{View, say}};
use crate::{Card, Word, card_state::state, fresh::{pages, try_update::TryUpdate}, spec::said};

pub(super) struct Row {
    plugin: String,
    title: SharedString,
    runtime: Word,
    brief: &'static str,
    official: bool,
    developing: bool,
    maker: Word,
    summary: SharedString,
    twin: Option<SharedString>,
    icon: IconSource,
    settings: bool,
    parts: usize,
    switch: Switch,
}

impl Row {
    pub(super) fn new(view: &FreshSettings, card: &Card, lang: Lang) -> Self {
        Self {
            plugin: card.plugin.clone(),
            title: said(&card.title, lang),
            runtime: Word::runtime(card.runtime),
            brief: Word::runtime_brief(card.runtime),
            official: card.official,
            developing: view.known.facts.developing.has(&card.plugin),
            maker: view.known.facts.maker_of(card),
            summary: said(&card.summary, lang),
            twin: view.known.facts.told_apart(card, lang),
            icon: card.icon.clone().unwrap_or_else(|| "puzzle".into()),
            settings: card.settings,
            parts: view.known.facts.parts_of(&card.plugin).count(),
            switch: Switch::new(view, card, lang),
        }
    }

    fn name(&self, action: Word, lang: Lang) -> String {
        let twin = self.twin.as_ref().map(|twin| format!(" · {twin}")).unwrap_or_default();
        format!("{} · {}{twin}", action.text(lang), self.title)
    }

    fn label(&self) -> Word {
        match self.switch.status {
            Word::NodeUnavailable => Word::PluginNeedsNode,
            Word::StateWaiting => Word::PluginWaiting,
            Word::StateSlowed => Word::PluginSlowed,
            Word::StateFaults => Word::PluginStopped,
            word => word,
        }
    }

    pub(super) fn draw(&self, this: &WeakEntity<FreshSettings>, lang: Lang, view: View, room: Room, focus: FocusHandle, selected: bool) -> impl IntoElement + use<> {
        let shape = match view {
            View::List => Shape::Row,
            View::Compact | View::Split => Shape::Compact,
            View::Cards => Shape::Tile,
        };
        let (to, plugin) = (this.clone(), self.plugin.clone());
        let open = move |window: &mut Window, cx: &mut App| {
            to.try_update(cx, |this, cx| {
                this.enter(pages::plugin_page(&plugin).into(), window, cx);
            });
        };
        let (to, plugin) = (this.clone(), self.plugin.clone());
        let peek = move |_: &mut Window, cx: &mut App| {
            to.try_update(cx, |this, cx| {
                this.shelf.peeked = Some(plugin.clone());
                this.shelf.peeking = true;
                cx.notify();
            });
        };
        let note = match (&self.twin, self.summary.is_empty()) {
            (Some(twin), false) if room != Room::Narrow => format!("{twin} · {}", self.summary),
            (Some(twin), _) => twin.to_string(),
            (None, true) => self.plugin.clone(),
            _ => self.summary.to_string(),
        };
        let note = match (self.parts, lang) {
            (0, _) => note,
            (count, Lang::Zh) => format!("{count} 个子插件 · {note}"),
            (1, Lang::En) => format!("1 part · {note}"),
            (count, Lang::En) => format!("{count} parts · {note}"),
        };
        let source = self.maker;
        let origin = format!("{} · {} · {}", self.runtime.text(lang), source.text(lang), self.plugin);
        let tip = format!("{}\n{origin}\n{}\n{note}", self.title, self.switch.description);
        let brief = self.label();
        let state = match brief {
            Word::StateNotNeeded => say(lang, ("暂时无需运行", "Not needed now")),
            Word::StateOff if self.switch.saved != Some(false) => say(lang, ("未运行", "Not running")),
            _ => brief.shared(lang),
        };
        let source = if self.official { String::new() } else { format!(" · {}", self.maker.text(lang)) };
        let name = if view == View::Split {
            format!("{} · {origin} · {}", self.title, self.switch.description)
        } else {
            format!("{} · {}{source} · {note} · {state}", self.title, self.runtime.text(lang))
        };
        let active = !matches!(brief, Word::StateOff | Word::StateRunning | Word::StateIdle);
        let note = match view {
            View::Cards | View::List if active => format!("{} · {state} · {note}", self.runtime.text(lang)),
            View::Cards | View::List => format!("{} · {note}", self.runtime.text(lang)),
            _ => note,
        };
        let title = match (&self.twin, shape) {
            (Some(twin), Shape::Compact) => format!("{twin} · {}", self.title).into(),
            _ => self.title.clone(),
        };
        let mut entry = Entry::new(SharedString::from(self.plugin.clone()), title)
            .shape(shape)
            .selected(selected)
            .name(name)
            .focus(focus)
            .note(note)
            .on_press({
                let (open, split) = (open.clone(), view == View::Split);
                move |window, cx| if split { open(window, cx) } else { peek(window, cx) }
            });
        if !self.official && view == View::List && room == Room::Wide || self.developing && view != View::Split {
            entry = entry.badge(self.maker.shared(lang), Tone::Accent);
        }
        if view == View::Compact {
            entry = entry.badge(self.runtime.shared(lang), Tone::Dim);
            if active && room != Room::Narrow {
                entry = entry.badge(state, self.switch.tone);
            }
        } else if view == View::Split {
            entry = entry.badge(self.brief, if active { self.switch.tone } else { Tone::Dim });
        }
        if room != Room::Narrow || view != View::List {
            entry = entry.icon(self.icon.clone());
        }
        if view == View::Split {
            if self.switch.saved == Some(true) {
                entry = entry.after(Badge::new(BadgeKind::Dot).paint(Tone::Good));
            } else if self.switch.saved.is_none() {
                entry = entry.after(Badge::text("?").paint(Tone::Dim));
            }
            return Stack::new(SharedString::from(self.plugin.clone())).tip(tip).child(entry);
        }
        if self.settings && view != View::Compact {
            let name = self.name(Word::PluginSettingsOpen, lang);
            entry = entry.after(Button::icon_only("gear", "settings", name).on_press(open));
        }
        let entry = entry.after(self.switch.toggle(this));
        Stack::new(SharedString::from(self.plugin.clone())).tip(tip).child(entry)
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn plugin_head(&self, card: &Card, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let (heading, info) = self.installed_head(card, true, lang, cx);
        Stack::new("plugin-head").gap(Size::M).child(heading).child(info).into_any_element()
    }

    pub(super) fn installed_head(&self, card: &Card, summary: bool, lang: Lang, cx: &Context<Self>) -> (AnyElement, AnyElement) {
        let row = Row::new(self, card, lang);
        let this = cx.entity().downgrade();
        let heading = div()
            .id(SharedString::from(row.plugin.clone()))
            .flex()
            .w_full()
            .items_center()
            .gap(unit(12.0))
            .child(Icon::new(row.icon.clone()).size(Size::L).paint(Tone::Dim))
            .child(Text::plain("title", row.title.clone()).bold(true).size(Size::L).grow(true).lines(2))
            .child(row.switch.toggle(&this));
        let identity = Stack::new("identity")
            .across()
            .wrap(true)
            .gap(Size::M)
            .child(Badge::text(row.runtime.shared(lang)).paint(Tone::Dim))
            .when(card.official, |made| made.child(Badge::text(Word::ShopOfficial.shared(lang)).paint(Tone::Dim)))
            .when(row.developing, |made| made.child(Badge::text(Word::InDevelopment.shared(lang)).paint(Tone::Accent)))
            .child(Text::plain("id", row.plugin.clone()).size(Size::S).paint(Tone::Dim).selectable(true))
            .when(!card.version.is_empty(), |made| {
                made.child(Text::plain("version", card.version.clone()).size(Size::S).paint(Tone::Dim))
            });
        let notice = div()
            .w_full()
            .flex()
            .items_center()
            .gap(unit(8.0))
            .child(Text::plain("status", row.switch.description.clone()).size(Size::S).paint(row.switch.tone).grow(true).lines(4))
            .children(row.switch.retry(&this));
        let (word, _, why) = state(card);
        let label = if row.switch.status == Word::StatePaused { Word::StatePaused } else { word };
        let fault = why.filter(|why| !why.is_empty()).map(|why| format!("{} · {why}", label.text(lang)));
        let info = Stack::new(SharedString::from(format!("about-{}", row.plugin)))
            .gap(Size::M)
            .child(identity)
            .child(notice)
            .children(fault.map(|why| Text::plain("why", why).size(Size::S).paint(row.switch.tone).lines(4)))
            .children(self.switch_feedback(Some(card), lang, cx))
            .when(summary && !row.summary.is_empty(), |made| {
                made.child(Text::plain("summary", row.summary).size(Size::S).paint(Tone::Dim).lines(2))
            });
        (heading.into_any_element(), info.into_any_element())
    }
}
