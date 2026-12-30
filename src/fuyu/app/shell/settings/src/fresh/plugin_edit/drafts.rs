use std::rc::Rc;

use app_kit::{
    Lang, Size, Tone, button::Button,
    form::{Control, Field, Form, FormEvent},
    popover::Popover,
    stack::{Align, Fill, Stack},
    text::Text, unit,
};
use fuyu_api::{PluginRuntime, Words};
use gpui::{AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window, div};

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
        self.plugin_edit.reviewing = None;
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

    pub(in crate::fresh) fn draft_entries(&self, lang: Lang, bare: bool, maker: Maker, cx: &Context<Self>) -> Option<AnyElement> {
        let mut buttons = Vec::new();
        for (index, group) in [Some(true), Some(false), None].into_iter().enumerate() {
            if !bare && group.is_some_and(|official| !maker.takes(official)) {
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
            let open = self.draft_group(group).any(|(_, issue)| self.plugin_edit.reviewing == Some(issue.revision));
            let (show, to) = (cx.weak_entity(), cx.weak_entity());
            let revision = first.revision;
            let popover = Popover::button(("draft-review", index), button, move |_, cx| {
                show.read_with(cx, |view, _| view.draft_panel(group, lang, &show))
                    .ok().flatten().unwrap_or_else(|| div().into_any_element())
            })
            .name(label).in_the_middle().width(440.0).open(open)
            .on_open(move |wanted, _, cx| {
                let _ = to.update(cx, |this, cx| {
                    if this.at != pages::PLUGIN_LIST { return; }
                    if wanted {
                        this.plugin_edit.reviewing = Some(revision);
                    } else if this.draft_group(group).any(|(_, issue)| this.plugin_edit.reviewing == Some(issue.revision)) {
                        this.plugin_edit.reviewing = None;
                    }
                    cx.notify();
                });
            });
            buttons.push(popover);
        }
        (!buttons.is_empty()).then(|| div().flex_none().w_full().flex().flex_wrap().gap(unit(6.0))
            .pb(unit(8.0)).children(buttons).into_any_element())
    }

    fn draft_panel(&self, group: Option<bool>, lang: Lang, to: &WeakEntity<Self>) -> Option<AnyElement> {
        let revision = self.plugin_edit.reviewing?;
        let entries: Vec<_> = self.draft_group(group).collect();
        let index = entries.iter().position(|(_, issue)| issue.revision == revision)?;
        let (id, issue) = entries[index];
        let source = &issue.source;
        let name = source.name(id, lang);
        let choose = |at: usize, icon: &'static str, label: SharedString| {
            let target = entries.get(at).map(|(_, issue)| issue.revision);
            let to = to.clone();
            Button::icon_only(icon, icon, label).size(Size::S).disabled(target.is_none()).on_press(move |_, cx| {
                let _ = to.update(cx, |this, cx| {
                    if this.plugin_edit.reviewing == Some(revision) && target.is_some() {
                        this.plugin_edit.reviewing = target;
                        cx.notify();
                    }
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
        let back = Button::new("draft-back", Word::StepBack.shared(lang)).size(Size::S).on_press(move |_, cx| {
            let _ = close.update(cx, |this, cx| {
                if this.plugin_edit.reviewing == Some(revision) {
                    this.plugin_edit.reviewing = None;
                    cx.notify();
                }
            });
        });
        let header = Stack::new("draft-header").across().align(Align::Between)
            .child(Text::plain("draft-kind", source.kind(lang)).size(Size::S).paint(Tone::Dim))
            .child(nav.child(back));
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
                if this.at == pages::PLUGIN_LIST && this.plugin_edit.reviewing == Some(revision) {
                    this.discard_revision(plugin.clone(), revision, window, cx);
                }
            });
        });
        Some(Stack::new("draft-panel").name(name).gap(Size::M)
            .child(header)
            .child(Stack::new("draft-origin").gap(Size::Xs)
                .child(Text::plain("title", spec::said(&source.title, lang)).bold(true))
                .child(Text::plain("original-id", id.to_owned()).selectable(true).size(Size::S)))
            .child(Text::plain("identity", status).size(Size::S).paint(Tone::Warn))
            .child(values)
            .child(div().flex().justify_end().child(discard))
            .into_any_element())
    }
}
