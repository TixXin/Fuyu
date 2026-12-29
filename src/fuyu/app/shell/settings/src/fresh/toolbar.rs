use app_kit::{
    Lang, Opt, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    choice::Choice,
    drawer::Drawer,
    entry::Entry,
    icon::Icon,
    popover::Popover,
    stack::{Fill, Stack},
    tab_pill::TabPill,
    text::Text,
    time_text::{Clock, TimeText},
    toggle::Toggle,
    unit,
};
use gpui::{AnyElement, App, Context, Div, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window, div, px};
use serde::{Deserialize, Serialize};

use super::{FreshSettings, before::Before, market};
use crate::{Word, shop::Shop};

const FILTER_WIDE: f32 = 340.0;
const MAKERS: [(Maker, &str, Word); 3] = [
    (Maker::All, "all", Word::ShownAll),
    (Maker::Official, "official", Word::ShopOfficial),
    (Maker::Community, "community", Word::ShownCommunity),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Maker {
    #[default]
    All,
    Official,
    Community,
}

impl Maker {
    pub(super) const fn takes(self, official: bool) -> bool {
        match self {
            Self::All => true,
            Self::Official => official,
            Self::Community => !official,
        }
    }
}

pub(super) fn maker_switch(
    now: Maker,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, Maker, &mut Context<FreshSettings>) + 'static,
) -> TabPill {
    let to = to.clone();
    let picked = MAKERS.iter().find(|one| one.0 == now).map_or("all", |one| one.1);
    MAKERS
        .into_iter()
        .fold(TabPill::new("maker", Word::ShownWhich.shared(lang)).icons(false).small(), |pill, (_, id, word)| {
            pill.tab(id, word.shared(lang), "circle")
        })
        .picked(picked)
        .on_pick(move |id, _, cx| {
            let Some(picked) = MAKERS.iter().find(|one| id == one.1) else { return };
            let _ = to.update(cx, |this, cx| {
                set(this, picked.0, cx);
                cx.notify();
            });
        })
}

pub(super) fn chips<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: SharedString,
    every: &'static [(T, &'static str, Word)],
    now: T,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, T, &mut Context<FreshSettings>) + 'static,
) -> Choice {
    let to = to.clone();
    let value = every.iter().find(|one| one.0 == now).map_or("", |one| one.1);
    Choice::new(id, name, every.iter().map(|(_, id, word)| Opt::new(*id, word.shared(lang)))).picked([value]).on_pick(move |picks, _, cx| {
        let Some(picked) = picks.into_iter().next().and_then(|id| every.iter().find(|one| id == one.1)) else { return };
        let _ = to.update(cx, |this, cx| {
            set(this, picked.0, cx);
            cx.notify();
        });
    })
}

pub(super) fn group(id: &'static str, heading: SharedString, child: impl IntoElement) -> Stack {
    Stack::new(id).gap(Size::S).child(Text::plain("heading", heading).size(Size::S).paint(Tone::Dim)).child(child)
}

pub(super) fn switch(
    id: &'static str,
    label: SharedString,
    on: bool,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, bool) + 'static,
) -> impl IntoElement {
    let to = to.clone();
    super::body::flush(Toggle::new(id, label, on).on_change(move |on, _, cx| {
        let _ = to.update(cx, |this, cx| {
            set(this, on);
            cx.notify();
        });
    }))
}

pub(super) fn filter_button(
    count: usize,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    clear: fn(&mut FreshSettings),
    groups: impl Fn(&FreshSettings, Lang, &WeakEntity<FreshSettings>) -> Vec<AnyElement> + 'static,
) -> Popover {
    let name = Word::Filter.shared(lang);
    let said = if count > 0 { format!("{name} · {count}").into() } else { name.clone() };
    let button = if count > 0 {
        Button::new("filter-button", count.to_string())
            .name(said)
            .icon("list-filter")
            .tone(Tone::Accent)
            .style(ButtonStyle::Plain)
    } else {
        Button::icon_only("filter-button", "list-filter", said)
    };
    let to = to.clone();
    Popover::button("filter", button, move |_, cx| {
        let Some(view) = to.upgrade() else { return div().into_any_element() };
        let groups = groups(view.read(cx), lang, &to);
        let cleared = to.clone();
        let reset = Button::new("clear", Word::FilterClear.shared(lang)).size(Size::S).disabled(count == 0).on_press(move |_, cx| {
            let _ = cleared.update(cx, |this, cx| {
                clear(this);
                cx.notify();
            });
        });
        Stack::new("filters").gap(Size::L).children(groups).child(div().flex().justify_end().child(reset)).into_any_element()
    })
    .name(name)
    .width(FILTER_WIDE)
}

pub(super) fn toolbar(search: AnyElement, maker: TabPill, actions: Vec<AnyElement>, width: f32, theme: &Theme) -> AnyElement {
    let stack_below = if theme.lang == Lang::Zh { 520.0 } else { 560.0 };
    let tools = div().flex_none().flex().items_center().gap(unit(4.0)).children(actions);
    if width > 0.0 && width < stack_below {
        return div()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(8.0))
            .child(div().w_full().child(search))
            .child(div().w_full().flex().flex_wrap().items_center().justify_between().gap(unit(8.0)).child(maker).child(tools))
            .into_any_element();
    }
    let divider = div().flex_none().w(px(1.0)).h(unit(16.0)).bg(theme.colors.line);
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(unit(10.0))
        .child(div().flex_1().min_w(unit(180.0)).child(search))
        .child(div().flex_none().flex().items_center().gap(unit(8.0)).child(maker).child(divider).child(tools))
        .into_any_element()
}

pub(super) fn header_bar(measure: AnyElement, top: AnyElement, bottom: AnyElement, theme: &Theme) -> Div {
    div()
        .relative()
        .flex_none()
        .w_full()
        .pb(unit(10.0))
        .border_b_1()
        .border_color(theme.colors.line)
        .flex()
        .flex_col()
        .gap(unit(8.0))
        .child(measure)
        .child(top)
        .child(bottom)
}

impl FreshSettings {
    pub(super) fn options_button(&self, name: Word, lang: Lang, cx: &Context<Self>) -> Button {
        let this = cx.weak_entity();
        let button = Button::icon_only("options", "settings", name.shared(lang)).on_press(move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                this.options = true;
                cx.notify();
            });
        });
        if self.options { button.tone(Tone::Accent).style(ButtonStyle::Plain) } else { button }
    }

    pub(super) fn drawer(&self, name: Word, lang: Lang, children: Vec<AnyElement>, cx: &Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let drawer = Drawer::new("page-options", name.shared(lang), Word::Close.shared(lang), self.options)
            .on_close(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.options = false;
                    cx.notify();
                });
            })
            .children(children);
        div().absolute().child(drawer).into_any_element()
    }

    pub(super) fn updates_card(&self, shop: &Shop, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let this = cx.weak_entity();
        let by_itself = Toggle::new("by-itself", Word::ShopByItself.shared(lang), shop.by_itself)
            .hint(Word::ShopByItselfHelp.shared(lang))
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if let Some(shop) = &mut this.known.facts.shop {
                        shop.by_itself = on;
                    }
                    this.changes += 1;
                    this.send(Box::new(move |source| source.update_by_itself(on).map(|()| None)), cx);
                    this.remember(market::BY_ITSELF.into(), Word::ShopByItself.shared(lang), Some(Before::Market { beta_of: None, on: !on }), cx);
                });
            });
        let checked = shop.checked.map(|at| {
            Stack::new("checked")
                .across()
                .gap(Size::Xs)
                .child(Text::plain("checked", Word::ShopChecked.shared(lang)).size(Size::S).paint(Tone::Dim))
                .child(TimeText::new("at", Clock::Ago(at)).size(Size::S).paint(Tone::Dim))
        });
        Stack::new("updates")
            .fill(Fill::Card)
            .padded(Size::L)
            .gap(Size::L)
            .child(super::body::flush(by_itself))
            .children(checked)
            .child(self.check_button(shop, lang, cx).wide(true))
            .into_any_element()
    }

    pub(super) fn check_button(&self, shop: &Shop, lang: Lang, cx: &Context<Self>) -> Button {
        let this = cx.weak_entity();
        Button::new("check", Word::ShopCheck.shared(lang)).icon("refresh-cw").busy(shop.is_checking).on_press(move |_, cx| {
            let _ = this.update(cx, |this, cx| this.do_in_market(None, |source| source.check_market(), cx));
        })
    }

    pub(super) fn links_card(&self, links: &[(&'static str, &'static str, Word)], lang: Lang, cx: &Context<Self>) -> AnyElement {
        let rows = links.iter().map(|&(page, icon, word)| {
            let this = cx.weak_entity();
            let open = move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.options = false;
                    this.enter(page.into(), window, cx);
                });
            };
            Entry::new(page, word.shared(lang)).icon(icon).after(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim)).on_press(open)
        });
        Stack::new("links").fill(Fill::Card).children(rows).into_any_element()
    }
}
