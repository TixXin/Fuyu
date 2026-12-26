use app_kernel::{Status, Why, supports_runtime};
use app_kit::{
    Lang, Size, Theme, Tone,
    badge::Badge,
    button::Button,
    entry::Entry,
    icon::{Icon, IconSource},
    stack::Stack,
    text::Text,
    toggle::Toggle,
    unit,
};
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window,
    div, prelude::FluentBuilder,
};

use super::{FreshSettings, Room, enabled};
use crate::{Card, Word, fresh::pages, spec::said, window::plugins::state};

pub(super) struct Row {
    plugin: String,
    title: SharedString,
    runtime: Word,
    summary: SharedString,
    icon: IconSource,
    status: Word,
    tone: Tone,
    settings: bool,
    on: bool,
    disabled: bool,
    selected: bool,
}

impl Row {
    pub(super) fn new(view: &FreshSettings, card: &Card, lang: Lang) -> Self {
        let (status, tone, _) = state(card);
        let wanted = view.busy.get(&card.plugin).copied();
        Self {
            plugin: card.plugin.clone(),
            title: said(&card.title, lang),
            runtime: Word::runtime(card.runtime),
            summary: said(&card.summary, lang),
            icon: card.icon.clone().unwrap_or_else(|| "puzzle".into()),
            status: if status == Word::StateBroken { Word::PluginFailed } else { status },
            tone,
            settings: card.settings,
            on: wanted.unwrap_or_else(|| enabled(card)),
            disabled: !supports_runtime(card.runtime) || wanted.is_some(),
            selected: view.shelf.selected.as_ref() == Some(&card.plugin),
        }
    }

    fn name(&self, action: Word, lang: Lang) -> String {
        format!("{} · {} · {} · {}", action.text(lang), self.title, self.runtime.text(lang), self.plugin)
    }

    fn toggle(&self, this: &WeakEntity<FreshSettings>, lang: Lang) -> Toggle {
        let (this, plugin) = (this.clone(), self.plugin.clone());
        Toggle::new("on", self.name(Word::PluginEnabled, lang), self.on)
            .bare()
            .disabled(self.disabled)
            .hint(self.status.shared(lang))
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| this.turn(plugin.clone(), on, cx));
            })
    }

    fn label(&self, room: Room) -> Word {
        match self.status {
            Word::NodeUnavailable => Word::PluginNeedsNode,
            Word::StateNotNeeded if room != Room::Wide => Word::PluginNeedsApp,
            Word::StateWaiting if room != Room::Wide => Word::PluginWaiting,
            Word::StateSlowed if room != Room::Wide => Word::PluginSlowed,
            Word::StateFaults if room != Room::Wide => Word::PluginStopped,
            word => word,
        }
    }

    pub(super) fn draw(&self, this: &WeakEntity<FreshSettings>, lang: Lang, room: Room, theme: &Theme) -> impl IntoElement + use<> {
        let (to, plugin) = (this.clone(), self.plugin.clone());
        let open = move |window: &mut Window, cx: &mut App| {
            let _ = to.update(cx, |this, cx| {
                this.shelf.selected = Some(plugin.clone());
                this.enter(pages::plugin_page(&plugin).into(), window, cx);
            });
        };
        let mut note = format!("{} · {}", self.runtime.text(lang), self.plugin);
        let tip = format!("{}\n{note}\n{}", self.title, self.status.text(lang));
        if room != Room::Narrow && !self.summary.is_empty() {
            note.push_str(" · ");
            note.push_str(&self.summary);
        }
        let mut entry = Entry::new(SharedString::from(self.plugin.clone()), self.title.clone())
            .note(note)
            .badge(self.label(room).shared(lang), self.tone)
            .on_press(open.clone());
        if room != Room::Narrow {
            entry = entry.icon(self.icon.clone());
        }
        if self.settings {
            let name = self.name(Word::PluginSettingsOpen, lang);
            entry = entry.after(Button::icon_only("gear", "settings", name).on_press(open));
        }
        let entry = entry.after(self.toggle(this, lang));
        div()
            .w_full()
            .when(self.selected, |made| made.rounded(theme.radius(app_kit::Radius::Medium)).bg(theme.colors.hover))
            .child(Stack::new(SharedString::from(self.plugin.clone())).tip(tip).child(entry))
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn plugin_head(&self, card: &Card, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let row = Row::new(self, card, lang);
        let this = cx.entity().downgrade();
        let heading = div()
            .flex()
            .w_full()
            .items_center()
            .gap(unit(12.0))
            .child(Icon::new(row.icon.clone()).size(Size::L).paint(Tone::Dim))
            .child(Text::plain("title", row.title.clone()).bold(true).size(Size::L).grow(true))
            .child(row.toggle(&this, lang));
        let identity = Stack::new("identity")
            .across()
            .wrap(true)
            .gap(Size::M)
            .child(Badge::text(row.runtime.shared(lang)).paint(Tone::Dim))
            .child(Text::plain("id", row.plugin.clone()).size(Size::S).selectable(true))
            .when(!card.version.is_empty(), |made| {
                made.child(Text::plain("version", card.version.clone()).size(Size::S).paint(Tone::Dim))
            });
        let mut message = row.status.text(lang).to_owned();
        if let Some(why) = state(card).2.filter(|why| !why.is_empty()) {
            message.push_str(" · ");
            message.push_str(why);
        }
        let retry = matches!(card.status, Status::Broken { .. } | Status::Off { why: Some(Why::Faults { .. }) });
        let notice = div()
            .w_full()
            .flex()
            .items_center()
            .gap(unit(8.0))
            .child(Text::plain("status", message).size(Size::S).paint(row.tone).grow(true).lines(4))
            .when(retry, |made| {
                let plugin = row.plugin.clone();
                let button = Button::new("retry", Word::PluginRetry.shared(lang))
                    .name(row.name(Word::PluginRetry, lang))
                    .disabled(row.disabled)
                    .size(Size::S)
                    .on_press(move |_, cx| {
                        let _ = this.update(cx, |this, cx| this.turn(plugin.clone(), true, cx));
                    });
                made.child(button)
            });
        Stack::new(SharedString::from(row.plugin))
            .gap(Size::M)
            .child(heading)
            .child(identity)
            .child(notice)
            .when(!row.summary.is_empty(), |made| {
                made.child(Text::plain("summary", row.summary).size(Size::S).paint(Tone::Dim).lines(2))
            })
            .into_any_element()
    }
}
