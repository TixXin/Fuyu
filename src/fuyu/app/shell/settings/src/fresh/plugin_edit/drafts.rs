mod focus;

pub(super) use focus::Review;

use std::rc::Rc;

use app_kit::{
    Lang, Size, Tone, button::Button,
    form::{Control, Field, Form, FormEvent},
    popover::Popover,
    stack::{Align, Fill, Stack},
    text::Text, unit,
};
use fuyu_api::{PluginRuntime, Words};
use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div,
};

use super::{Facts, Failure, FreshSettings, PluginSnapshot, Word, pages, spec, store, undo};
use crate::fresh::toolbar::Maker;

#[derive(Clone)]
pub(super) struct Origin {
    title: Words,
    official: Option<bool>,
    runtime: Option<PluginRuntime>,
    installation: store::ReadOwner,
}

impl Origin {
    pub(super) fn capture(facts: &Facts, snapshot: &PluginSnapshot) -> Option<Self> {
        let id = snapshot.plugin();
        let entry = facts.entries.iter().find(|entry| entry.plugin == id)?;
        let mut cards = facts.cards.iter().filter(|card| card.plugin == id);
        let card = cards.next().filter(|_| cards.next().is_none());
        Some(Self {
            title: card.map_or(&entry.title, |card| &card.title).clone(),
            official: card.map(|card| card.official),
            runtime: card.map(|card| card.runtime),
            installation: if snapshot.is_demo() { store::ReadOwner::default() } else { entry.values.read_owner.clone() },
        })
    }

    pub(super) fn current(&self, view: &FreshSettings, id: &str) -> bool {
        let Some(Ok(owner)) = view.known.plugins.get(id) else { return false };
        let facts = &view.known.facts;
        let Some(entry) = facts.entries.iter().find(|entry| entry.plugin == id) else { return false };
        let Some(card) = facts.card(id) else { return false };
        view.loaded && view.reading.get() == view.plugin_edit.read && !owner.confirmed.is_demo()
            && self.runtime == Some(card.runtime) && self.official == Some(card.official)
            && self.installation == entry.values.read_owner
            && undo::installed(view.source.as_ref(), &owner.confirmed, Some(entry))
    }

    fn kind(&self, lang: Lang) -> String {
        let maker = category(self.official).text(lang);
        let runtime = self.runtime.map_or(Word::SidebarUnknown, Word::runtime).text(lang);
        format!("{maker} · {runtime}")
    }

    fn name(&self, id: &str, lang: Lang) -> String {
        format!("{} · {} · {id}", self.kind(lang), spec::said(&self.title, lang))
    }
}

fn category(official: Option<bool>) -> Word {
    match official {
        Some(true) => Word::ShopOfficial,
        Some(false) => Word::ShownCommunity,
        None => Word::SidebarUnknown,
    }
}

const DISCARD: &str = " discard-draft ";

pub(super) fn discard_revision(key: &str) -> Option<u64> {
    key.strip_prefix(DISCARD)?.parse().ok()
}

fn discard_button(revision: u64, name: &str, lang: Lang) -> Button {
    let label = Word::PluginEditDiscard.shared(lang);
    let confirm = spec::text(lang, "确认放弃", "Confirm discard");
    Button::new(("discard-draft", revision as usize), label.clone())
        .name(format!("{label} · {name}"))
        .confirm_name(format!("{confirm} · {name}"))
        .confirm(confirm).without_tooltip().tone(Tone::Danger)
}

pub(super) fn discard_field(form: &Entity<Form>, id: &str, issue: &Failure, lang: Lang) -> Field {
    let revision = issue.revision;
    let key = SharedString::from(format!("{DISCARD}{revision}"));
    let sent = key.clone();
    let form = form.downgrade();
    let name = issue.source.name(id, lang);
    let control = if issue.discard {
        Control::Status { text: Word::ReadingSetting.shared(lang), tone: Tone::Dim }
    } else {
        Control::Custom(Rc::new(move |_, _| {
            let (form, sent) = (form.clone(), sent.clone());
            discard_button(revision, &name, lang).on_press(move |_, cx| {
                let _ = form.update(cx, |_, cx| cx.emit(FormEvent::Press(sent.clone())));
            }).into_any_element()
        }))
    };
    Field::new(key, Word::PluginEditDraft.shared(lang), control).help(issue.source.name(id, lang))
}

impl FreshSettings {
    pub(super) fn discard_revision(&mut self, plugin: String, revision: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(issue) = self.plugin_edit.failed.get_mut(&plugin) else { return };
        if issue.revision != revision || issue.discard { return; }
        issue.discard = true;
        self.plugin_edit.review.leave();
        self.problem = None;
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    fn draft_group(&self, official: Option<bool>) -> impl Iterator<Item = (&str, &Failure)> {
        self.plugin_edit.failed.iter()
            .filter(move |(_, issue)| !issue.discard && issue.source.official == official)
            .map(|(id, issue)| (id.as_str(), issue))
    }

    pub(in crate::fresh) fn draft_entries(
        &mut self, lang: Lang, bare: bool, maker: Maker, window: &mut Window, cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let visible = |group: Option<bool>| bare || group.is_none_or(|official| maker.takes(official));
        if let Some((group, revision)) = self.plugin_edit.review.current
            && (!visible(group) || !self.draft_group(group).any(|(_, issue)| issue.revision == revision))
        {
            self.plugin_edit.review.leave();
            if !visible(group) || self.draft_group(group).next().is_none() {
                self.return_draft_focus(window, cx);
            }
        }
        let visit = self.plugin_edit.review.visit;
        let mut buttons = Vec::new();
        for (index, group) in [Some(true), Some(false), None].into_iter().enumerate() {
            if !visible(group) {
                continue;
            }
            let mut drafts = self.draft_group(group);
            let Some((_, first)) = drafts.next() else { continue };
            let count = 1 + drafts.count();
            let category = category(group).text(lang);
            let label = match lang {
                Lang::Zh => format!("{category}草稿 · {count}"),
                Lang::En => format!("{category} drafts · {count}"),
            };
            let button = Button::new(("draft-entry", index), label.clone()).size(Size::S).tone(Tone::Warn);
            let open = self.plugin_edit.review.current.is_some_and(|(active, _)| active == group);
            let (show, to) = (cx.weak_entity(), cx.weak_entity());
            let revision = first.revision;
            let popover = Popover::button(("draft-review", index), button, move |window, cx| {
                show.read_with(cx, |view, cx| view.draft_panel(group, lang, &show, window, cx))
                    .ok().flatten().unwrap_or_else(|| div().into_any_element())
            })
            .name(label).in_the_middle().width(440.0).open(open)
            .on_open(move |wanted, _, cx| {
                let _ = to.update(cx, |this, cx| {
                    if this.at != pages::PLUGIN_LIST || this.plugin_edit.review.visit != visit {
                        return;
                    }
                    if wanted && this.plugin_edit.review.current.is_none()
                        && this.draft_group(group).next().is_some_and(|(_, first)| first.revision == revision)
                    {
                        this.plugin_edit.review.show(group, revision);
                    } else if !wanted && open {
                        this.plugin_edit.review.leave();
                    } else {
                        return;
                    }
                    cx.notify();
                });
            });
            buttons.push(popover);
        }
        (!buttons.is_empty()).then(|| div().flex_none().w_full().flex().flex_wrap().gap(unit(6.0))
            .pb(unit(8.0)).children(buttons).into_any_element())
    }

    fn draft_panel(
        &self, group: Option<bool>, lang: Lang, to: &WeakEntity<Self>, window: &Window, cx: &gpui::App,
    ) -> Option<AnyElement> {
        let review = &self.plugin_edit.review;
        let visit = review.visit;
        let (active, revision) = review.current?;
        if active != group { return None; }
        let entries: Vec<_> = self.draft_group(group).collect();
        let index = entries.iter().position(|(_, issue)| issue.revision == revision)?;
        let (id, issue) = entries[index];
        let source = &issue.source;
        let name = focus::name(lang, source.name(id, lang), index + 1, entries.len());
        let before_back = cx.focus_handle();
        let choose = |at: usize, icon: &'static str, label: SharedString| {
            let target = entries.get(at).map(|(_, issue)| issue.revision);
            let to = to.clone();
            let marker = before_back.clone();
            let boundary = at == 0 || at == entries.len() - 1;
            Button::icon_only(icon, icon, label.clone()).name(format!("{label} · {name}"))
                .size(Size::S).disabled(target.is_none()).on_press(move |window, cx| {
                    let _ = to.update(cx, |this, cx| {
                        let Some(target) = target else { return };
                        if !this.reviewing(visit, group, revision)
                            || !this.draft_group(group).any(|(_, issue)| issue.revision == target)
                        {
                            return;
                        }
                        if boundary {
                            focus::focus_button(&marker, window, cx);
                        }
                        this.plugin_edit.review.show(group, target);
                        cx.notify();
                    });
                })
        };
        let mut nav = Stack::new("draft-nav").across().gap(Size::S);
        if entries.len() > 1 {
            nav = nav.child(choose(index.wrapping_sub(1), "chevron-left", spec::text(lang, "上一份", "Previous draft")))
                .child(Text::plain("draft-count", format!("{} / {}", index + 1, entries.len())).size(Size::S))
                .child(choose(index + 1, "chevron-right", spec::text(lang, "下一份", "Next draft")));
        }
        let close = to.clone();
        let back = Word::StepBack.shared(lang);
        let back = Button::new("draft-back", back.clone()).name(format!("{back} · {name}")).without_tooltip().size(Size::S).on_press(move |_, cx| {
            let _ = close.update(cx, |this, cx| {
                if this.reviewing(visit, group, revision) {
                    this.plugin_edit.review.leave();
                    cx.notify();
                }
            });
        });
        let header = Stack::new("draft-header").across().align(Align::Between)
            .child(Text::plain("draft-kind", source.kind(lang)).size(Size::S).paint(Tone::Dim))
            .child(nav.child(div().track_focus(&before_back).child(back)));
        let status = if source.current(self, id) {
            Word::PluginEditLocked.shared(lang)
        } else {
            spec::text(lang, "原安装未核实 · 只读", "Original installation unverified · Read only")
        };
        let mut values = Stack::new("draft-values").fill(Fill::Sunken).padded(Size::M).gap(Size::S);
        for (i, draft) in issue.drafts.values().enumerate() {
            values = values.child(Stack::new(("draft-field", i)).gap(Size::Xs)
                .child(Text::plain("field", spec::said(&draft.title, lang)).size(Size::S).paint(Tone::Dim))
                .child(Text::plain("value", draft.value(lang)).selectable(true)));
        }
        let (to, plugin) = (to.clone(), id.to_owned());
        let discard = discard_button(revision, &name, lang).size(Size::S).on_press(move |window, cx| {
            let _ = to.update(cx, |this, cx| {
                if this.reviewing(visit, group, revision) {
                    this.discard_revision(plugin.clone(), revision, window, cx);
                    if this.draft_group(group).next().is_none() {
                        this.return_draft_focus(window, cx);
                    }
                }
            });
        });
        let theme = app_kit::Theme::of(cx);
        let height = window.viewport_size().height * 0.84 - theme.space(Size::L).to_pixels(window.rem_size()) * 2.0;
        Some(div().id("draft-panel").role(gpui::Role::Group).aria_label(name)
            .flex().flex_col().max_h(height).gap(theme.space(Size::M))
            .capture_key_down(focus::browse(review.scroll.clone()))
            .child(div().flex_none().child(header))
            .child(div().flex_none().child(Stack::new("draft-origin").gap(Size::Xs)
                .child(Text::plain("title", spec::said(&source.title, lang)).bold(true).lines(1))
                .child(Text::plain("original-id", id.to_owned()).selectable(true).size(Size::S))))
            .child(div().min_h_0().id(("draft-body", visit as usize)).overflow_y_scroll().track_scroll(&review.scroll)
                .child(Stack::new("draft-content").gap(Size::M)
                    .child(Text::plain("identity", status).size(Size::S).paint(Tone::Warn))
                    .child(values)))
            .child(div().id(("draft-decision", visit as usize)).flex_none().flex().justify_end().child(discard))
            .into_any_element())
    }
}
