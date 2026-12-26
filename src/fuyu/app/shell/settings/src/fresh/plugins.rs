use std::{rc::Rc, sync::Arc};

use app_kernel::Status;
use app_kit::{
    Lang, Opt, Size, Tone,
    button::Button,
    choice::Choice,
    empty::{Empty, EmptyKind},
    entry::Entry,
    icon::IconSource,
    input::{Input, InputSent},
    side_shell::SideShell,
    text::Text,
    toggle::Toggle,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    Subscription, UniformListScrollHandle, WeakEntity, Window, div, uniform_list,
};

use super::{FreshSettings, pages, panels::looks};
use crate::{Act, Card, Word, spec::said, window::plugins::state};

const OUTDENT: f32 = 13.5;
const BETWEEN: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Shown {
    #[default]
    All,
    On,
    Settings,
}

impl Shown {
    const EVERY: [(Self, &str, Word); 3] = [
        (Self::All, "all", Word::ShownAll),
        (Self::On, "on", Word::ShownOn),
        (Self::Settings, "settings", Word::ShownSettings),
    ];

    fn takes(self, card: &Card) -> bool {
        match self {
            Self::All => true,
            Self::On => is_on(card),
            Self::Settings => card.settings,
        }
    }
}

pub(super) struct Shelf {
    pub(super) search: Entity<Input>,
    pub(super) query: SharedString,
    pub(super) shown: Shown,
    pub(super) scroll: UniformListScrollHandle,
    _heard: Subscription,
}

const fn is_on(card: &Card) -> bool {
    !matches!(card.status, Status::Off { .. })
}

fn matches(card: &Card, words: &[String]) -> bool {
    let (title, about) = (&card.title, &card.summary);
    let texts = [&title.zh, &title.en, &about.zh, &about.en, &card.plugin].map(|text| text.to_lowercase());
    words.iter().all(|word| texts.iter().any(|text| text.contains(word)))
}

impl Shelf {
    pub(super) fn new(lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let search = cx.new(|cx| Input::new(looks(Word::SearchPlugins, lang), window, cx));
        let heard = cx.subscribe(&search, |this, _, sent: &InputSent, cx| {
            let (InputSent::Text(text) | InputSent::Entered(text)) = sent;
            this.shelf.query = text.clone();
            cx.notify();
        });
        Self {
            search,
            query: SharedString::default(),
            shown: Shown::default(),
            scroll: UniformListScrollHandle::new(),
            _heard: heard,
        }
    }

    pub(super) fn speak(&self, lang: Lang, window: &mut Window, cx: &mut App) {
        self.search.update(cx, |search, cx| search.respec(looks(Word::SearchPlugins, lang), window, cx));
    }

    pub(super) fn reset(&mut self, window: &mut Window, cx: &mut App) {
        self.query = SharedString::default();
        self.shown = Shown::default();
        self.scroll = UniformListScrollHandle::new();
        self.search.update(cx, |search, cx| search.set_text("", window, cx));
    }
}

struct Row {
    plugin: String,
    title: SharedString,
    note: SharedString,
    icon: IconSource,
    badge: Option<(SharedString, Tone)>,
    settings: bool,
    on: bool,
    busy: bool,
}

impl Row {
    fn draw(&self, whole: bool, this: &WeakEntity<FreshSettings>, lang: Lang) -> Entry {
        let (to, page) = (this.clone(), SharedString::from(pages::plugin_page(&self.plugin)));
        let open = move |window: &mut Window, cx: &mut App| {
            let _ = to.update(cx, |this, cx| this.enter(page.clone(), window, cx));
        };
        let (this, plugin) = (this.clone(), self.plugin.clone());
        let toggle = Toggle::new("on", format!("{}: {}", self.title, Word::PluginOpen.text(lang)), self.on)
            .bare()
            .disabled(self.busy)
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| this.turn(plugin.clone(), on, cx));
            });
        let mut made = Entry::new(SharedString::from(self.plugin.clone()), self.title.clone())
            .icon(self.icon.clone())
            .note(self.note.clone());
        if let Some((words, tone)) = self.badge.clone() {
            made = made.badge(words, tone);
        }
        if whole {
            return made.after(toggle);
        }
        if self.settings {
            let name = format!("{}: {}", self.title, Word::PluginSettingsOpen.text(lang));
            made = made.after(Button::icon_only("gear", "settings", name).on_press(open.clone()));
        }
        made.after(toggle).on_press(open)
    }
}

impl FreshSettings {
    fn row(&self, card: &Card, lang: Lang) -> Row {
        let (word, tone, _) = state(card);
        let wanted = self.busy.get(&card.plugin).copied();
        let is_odd = matches!(tone, Tone::Warn | Tone::Danger);
        Row {
            plugin: card.plugin.clone(),
            title: said(&card.title, lang),
            note: said(&card.summary, lang),
            icon: card.icon.clone().unwrap_or_else(|| "puzzle".into()),
            badge: is_odd.then(|| (word.shared(lang), tone)),
            settings: card.settings,
            on: wanted.unwrap_or_else(|| is_on(card)),
            busy: wanted.is_some(),
        }
    }

    pub(super) fn plugin_head(&self, card: &Card, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let made = self.row(card, lang).draw(true, &cx.entity().downgrade(), lang);
        let (_, tone, why) = state(card);
        let why = why.map(|why| Text::plain("why", why.to_owned()).size(Size::S).paint(tone).lines(4));
        div()
            .flex_none()
            .child(div().mx(unit(-OUTDENT)).child(made))
            .children(why)
            .into_any_element()
    }

    pub(super) fn plugin_list(&self, official: bool, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let mut cards: Vec<&Card> = self.known.facts.cards.iter().filter(|card| card.official == official).collect();
        let empty = |kind, title: Word, hint: Word| Empty::new("nothing", kind, title.shared(lang)).hint(hint.shared(lang)).into_any_element();
        if cards.is_empty() {
            return if self.loaded {
                empty(EmptyKind::Nothing, Word::PluginsNothing, Word::PluginsHint)
            } else {
                Empty::new("loading", EmptyKind::Loading, "").rows(6).into_any_element()
            };
        }
        let words: Vec<_> = self.shelf.query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        cards.retain(|card| self.shelf.shown.takes(card) && matches(card, &words));
        cards.sort_by_cached_key(|card| said(&card.title, lang).to_lowercase());
        let this = cx.entity().downgrade();
        let rows: Rc<Vec<Row>> = Rc::new(cards.into_iter().map(|card| self.row(card, lang)).collect());
        let list = if rows.is_empty() {
            empty(EmptyKind::NoMatch, Word::SearchNothing, Word::SearchHint)
        } else {
            let (count, to) = (rows.len(), this.clone());
            let draw = move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| {
                let rows = rows[range].iter().map(|row| div().w_full().pb(unit(BETWEEN)).child(row.draw(false, &to, lang)));
                rows.collect::<Vec<_>>()
            };
            uniform_list("plugins", count, draw).track_scroll(&self.shelf.scroll).size_full().into_any_element()
        };
        let options = Shown::EVERY.map(|(_, id, word)| Opt::new(id, word.shared(lang)));
        let picked = Shown::EVERY.into_iter().find(|one| one.0 == self.shelf.shown).map(|one| one.1);
        let shown = Choice::new("shown", Word::ShownName.shared(lang), options).picked(picked).on_pick(move |picks, _, cx| {
            let _ = this.update(cx, |this, cx| {
                let found = Shown::EVERY.into_iter().find(|one| picks.iter().any(|id| id == one.1));
                this.shelf.shown = found.map(|one| one.0).unwrap_or_default();
                this.shelf.scroll = UniformListScrollHandle::new();
                cx.notify();
            });
        });
        let above = div()
            .flex_none()
            .w_full()
            .pb(unit(12.0))
            .flex()
            .items_center()
            .gap(unit(12.0))
            .child(div().flex_1().min_w_0().child(self.shelf.search.clone()))
            .child(div().flex_none().child(shown));
        div()
            .size_full()
            .px(unit(SideShell::INSET))
            .pt(unit(20.0))
            .flex()
            .flex_col()
            .child(above)
            .child(div().flex_1().min_h_0().mx(unit(-OUTDENT)).child(list))
            .into_any_element()
    }

    fn turn(&mut self, plugin: String, on: bool, cx: &mut Context<Self>) {
        if self.busy.insert(plugin.clone(), on).is_some() {
            return;
        }
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let act = if on { Act::TurnOn } else { Act::TurnOff };
            let doing = source.act(&plugin, act);
            let done = cx.background_spawn(doing).await;
            let read = this.update(cx, |this, cx| {
                if let Err(why) = done {
                    this.say_problem(Word::NotDone, &why, cx);
                }
                this.read(cx)
            });
            if let Ok(read) = read {
                read.await;
            }
            let _ = this.update(cx, |this, cx| {
                this.busy.remove(&plugin);
                cx.notify();
            });
        })
        .detach();
    }
}
