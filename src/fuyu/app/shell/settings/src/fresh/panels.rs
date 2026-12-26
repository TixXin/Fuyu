use app_kit::{
    Arrive, Lang, Size, Theme, Tone,
    capsule::Capsule,
    empty::{Empty, EmptyKind},
    icon::Icon,
    input::{Input, InputSent, InputSpec, SendWhen, draw},
    side_nav::{NavPicked, NavSection, NavState, SideNav},
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, Styled, Subscription, Window, div,
};

use super::{FreshSettings, known::Known, pages};
use crate::Word;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Panel {
    Menu,
    Search,
    Changed,
}

impl Panel {
    const ALL: [(Self, &str, Word, &str); 3] = [
        (Self::Menu, "menu", Word::PanelMenu, "menu"),
        (Self::Search, "search", Word::PanelSearch, "search"),
        (Self::Changed, "changed", Word::PanelChanged, "pencil-line"),
    ];

    const fn id(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    fn find(id: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|panel| panel.1 == id).map(|panel| panel.0)
    }
}

pub(super) struct Panels {
    pub(super) panel: Panel,
    pub(super) layout: super::SettingsLayout,
    menu: Entity<NavState>,
    pub(super) search: Entity<Input>,
    pub(super) query: SharedString,
    index: pages::Index,
    found: Entity<NavState>,
    finds: Vec<NavSection>,
    changed: Entity<NavState>,
    changes: Vec<NavSection>,
    lang: Lang,
    arrive: Arrive,
    _heard: [Subscription; 4],
}

pub(super) fn looks(word: Word, lang: Lang) -> InputSpec {
    InputSpec {
        name: word.shared(lang),
        placeholder: word.shared(lang),
        send: SendWhen::Every,
        max_chars: 100,
        before: Some(draw(|_, _| Icon::new("search").size(Size::S).paint(Tone::Dim).into_any_element())),
        ..InputSpec::default()
    }
}

impl Panels {
    pub(super) fn new(window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let lang = Theme::of(cx).lang;
        let menu = cx.new(|cx| NavState::new(pages::HOME, cx));
        let [found, changed] = [(), ()].map(|()| cx.new(|cx| NavState::new("", cx)));
        let search = cx.new(|cx| Input::new(looks(Word::Search, lang), window, cx));
        let heard = [
            cx.subscribe_in(&menu, window, |this, _, NavPicked(page): &NavPicked, window, cx| this.go(page.clone(), window, cx)),
            cx.subscribe_in(&found, window, FreshSettings::follow),
            cx.subscribe_in(&changed, window, FreshSettings::follow),
            cx.subscribe_in(&search, window, |this, _, sent: &InputSent, _, cx| {
                let (InputSent::Text(text) | InputSent::Entered(text)) = sent;
                if this.panels.query != *text {
                    this.panels.query = text.clone();
                    this.panels.find(&this.known, cx);
                }
                if matches!(sent, InputSent::Entered(_)) {
                    this.panels.pick_first(cx);
                }
            }),
        ];
        Self {
            panel: Panel::Menu,
            layout: super::SettingsLayout::default(),
            menu,
            search,
            query: SharedString::default(),
            index: pages::Index::default(),
            found,
            finds: Vec::new(),
            changed,
            changes: Vec::new(),
            lang,
            arrive: Arrive::default(),
            _heard: heard,
        }
    }

    pub(super) fn look_again(&mut self, known: &Known, cx: &mut Context<FreshSettings>) {
        (self.index, self.changes) = pages::Index::read(known, self.lang, &self.layout);
        self.find(known, cx);
    }

    fn find(&mut self, known: &Known, cx: &mut Context<FreshSettings>) {
        self.finds = self.index.search(&self.query, known, self.lang);
        cx.notify();
    }

    pub(super) fn speak(&mut self, known: &Known, window: &mut Window, cx: &mut Context<FreshSettings>) -> bool {
        let lang = Theme::of(cx).lang;
        let is_new = self.lang != lang;
        if is_new {
            self.lang = lang;
            self.search.update(cx, |search, cx| search.respec(looks(Word::Search, lang), window, cx));
            self.look_again(known, cx);
        }
        is_new
    }

    pub(super) fn point(&self, page: &str, top: &SharedString, cx: &mut App) {
        self.menu.update(cx, |menu, cx| menu.point(top, cx));
        for list in [&self.found, &self.changed] {
            list.update(cx, |list, cx| {
                if pages::page_of(list.picked()) != page {
                    list.clear(cx);
                }
            });
        }
    }

    fn pick_first(&self, cx: &mut App) {
        if let Some(item) = self.finds.first().and_then(|section| section.items.first()) {
            self.found.update(cx, |found, cx| found.pick(&item.id, cx));
        }
    }

    pub(super) fn capsule(&self, on_right: bool, cx: &Context<FreshSettings>) -> Capsule {
        let this = cx.entity().downgrade();
        let mut made = Capsule::new(("panels", usize::from(on_right)), Word::Pages.shared(self.lang));
        for (_, id, word, icon) in Panel::ALL {
            made = made.option(id, word.shared(self.lang), icon);
        }
        made.picked(self.panel.id()).on_pick(move |id, window, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(panel) = Panel::find(&id) {
                    this.show(panel, window, cx);
                }
            });
        })
    }

    pub(super) fn wide() -> f32 {
        Capsule::wide(3)
    }

    pub(super) fn sidebar(&self, window: &Window, cx: &App) -> impl Fn(bool, &mut Window, &mut App) -> AnyElement + use<> {
        let (panel, lang) = (self.panel, self.lang);
        let dress = self.arrive.dress(window, cx);
        let (sections, state) = match panel {
            Panel::Menu => (pages::menu(lang, &self.layout), self.menu.clone()),
            Panel::Search => (self.finds.clone(), self.found.clone()),
            Panel::Changed => (self.changes.clone(), self.changed.clone()),
        };
        let nothing = match panel {
            _ if !sections.is_empty() => None,
            Panel::Menu => None,
            Panel::Search if self.query.trim().is_empty() => None,
            Panel::Search => Some((EmptyKind::NoMatch, Word::SearchNothing, Word::SearchHint)),
            Panel::Changed => Some((EmptyKind::Nothing, Word::ChangedNothing, Word::ChangedHint)),
        };
        let first = sections.first().and_then(|section| section.items.first()).map(|item| item.id.clone());
        let search = (panel == Panel::Search).then(|| self.search.clone());
        let about = pages::about(lang, &self.layout);
        move |on_right, _, _| {
            let mut nav = SideNav::new((panel.id(), usize::from(on_right)), &state);
            for section in &sections {
                nav = nav.section(section.clone());
            }
            if panel == Panel::Menu {
                nav = nav.foot(about.clone());
            }
            let (down, first) = (state.clone(), first.clone());
            let search = search.clone().map(|search| {
                div()
                    .flex_none()
                    .px(unit(8.0))
                    .pb(unit(8.0))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key != "down" {
                            return;
                        }
                        if let Some(first) = &first {
                            cx.stop_propagation();
                            down.update(cx, |state, cx| {
                                state.focus(window, cx);
                                state.pick(first, cx);
                            });
                        }
                    })
                    .child(search)
            });
            let below = match nothing {
                Some((kind, title, hint)) => div()
                    .px(unit(8.0))
                    .child(Empty::new("nothing", kind, title.shared(lang)).hint(hint.shared(lang)))
                    .into_any_element(),
                None => nav.into_any_element(),
            };
            dress(div())
                .size_full()
                .flex()
                .flex_col()
                .children(search)
                .child(div().flex_1().min_h_0().w_full().child(below))
                .into_any_element()
        }
    }
}

impl FreshSettings {
    fn follow(&mut self, _: &Entity<NavState>, NavPicked(id): &NavPicked, window: &mut Window, cx: &mut Context<Self>) {
        self.go(pages::page_of(id).to_owned().into(), window, cx);
        if self.loaded && let Some(field) = pages::field_of(id)
            && self.rows.iter().any(|row| row.as_ref() == field)
        {
            let (field, scroll) = (field.to_owned(), self.scroll.clone());
            self.form.update(cx, |form, cx| form.point(field, Some(scroll), cx));
        }
    }

    pub(super) fn show(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.panels.panel;
        if before != panel {
            self.panels.panel = panel;
            let from = if panel as usize > before as usize { 1.0 } else { -1.0 };
            self.panels.arrive.start(from, cx);
            self.reload(cx);
        }
        if panel == Panel::Search {
            self.panels.search.update(cx, |search, cx| search.focus(window, cx));
        }
        cx.notify();
    }
}
