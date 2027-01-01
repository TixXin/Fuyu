use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    input::{MenuActivity, MenuSample},
    text::Text,
};
use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, SharedString, Styled, WeakEntity, Window, div, prelude::FluentBuilder, relative,
};

use super::{FreshSettings, Request, TryUpdate, Word, pages};
use crate::{Card, spec::said};

fn target(card: &Card, lang: Lang) -> SharedString {
    let title = said(&card.title, lang);
    let runtime = Word::runtime(card.runtime).text(lang);
    format!("{title} · {} · {runtime} · {}", card.plugin, card.version).into()
}

impl FreshSettings {
    pub(in crate::fresh) fn away_button(&self, card: &Card, keep_data: bool, lang: Lang, cx: &Context<Self>) -> Control {
        let target = target(card, lang);
        let expected = self.known.switch_for(card).ok();
        let busy = self.uninstalls.inactive || self.busy.contains_key(&card.plugin) || self.uninstalls.pending.contains_key(&card.plugin);
        let request = expected.filter(|_| !busy).map(|expected| Request {
            page: self.at.clone(),
            visit: self.arrive.visit,
            generation: self.uninstalls.generation,
            expected: expected.clone(),
            keep_data,
            target: target.clone(),
        });
        Control {
            view: cx.weak_entity(), request, keep_data, target, lang,
            in_page: pages::plugin_of(&self.at).is_some(), wide: false,
        }
    }

    /// Whose work stops when the plugin goes: its parts, and whoever asks it for something.
    fn left_behind(&self, card: &Card, lang: Lang) -> Vec<AnyElement> {
        let facts = &self.known.facts;
        let parts = facts.parts_of(&card.plugin).count();
        let others: Vec<_> = facts.cards.iter()
            .filter(|other| other.plugin != card.plugin && other.part_of.as_deref() != Some(&*card.plugin))
            .filter(|other| other.services.iter().any(|service| service.provider.as_deref() == Some(&*card.plugin)))
            .map(|other| said(&other.title, lang).to_string()).collect();
        let stops = (parts > 0).then(|| match lang {
            Lang::Zh => format!("它的 {parts} 个子插件会跟着停用，装回来就恢复"),
            Lang::En => format!("Its {parts} parts stop too and come back when it is installed again"),
        });
        let asks = (!others.is_empty()).then(|| match lang {
            Lang::Zh => format!("{} 在用它，卸载后会少一些功能", others.join("、")),
            Lang::En => format!("{} uses it and will do less without it", others.join(", ")),
        });
        stops.into_iter().chain(asks).enumerate()
            .map(|(at, words)| Text::plain(("left-behind", at), words).size(Size::S).paint(Tone::Warn).lines(3).into_any_element())
            .collect()
    }

    pub(in crate::fresh::plugin_about) fn plugin_away(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let actions = div().w_full().flex().flex_wrap().gap(theme.space(Size::S))
            .child(self.away_button(card, true, lang, cx))
            .child(self.away_button(card, false, lang, cx));
        div().w_full().flex().flex_col().gap(theme.space(Size::Xs))
            .child(Text::plain("uninstall-target", target(card, lang)).size(Size::S).bold(true))
            .children(self.left_behind(card, lang))
            .child(Text::plain("uninstall-loss", Word::UninstallLoss.shared(lang)).size(Size::S).paint(Tone::Dim))
            .child(actions)
            .into_any_element()
    }
}

#[derive(IntoElement)]
pub(in crate::fresh) struct Control {
    view: WeakEntity<FreshSettings>,
    request: Option<Request>,
    keep_data: bool,
    target: SharedString,
    lang: Lang,
    in_page: bool,
    wide: bool,
}

#[derive(Default)]
struct Shown {
    number: usize,
    request: Option<Request>,
    down: Option<&'static str>,
    menu: Option<MenuSample>,
}

impl Shown {
    fn bind(&mut self, request: Option<Request>) -> usize {
        let same = match (&self.request, &request) {
            (Some(before), Some(now)) => before.same(now),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.number += 1;
            self.request = request;
            self.down = None;
        }
        self.number
    }
}

impl Control {
    pub(in crate::fresh) fn wide(mut self, wide: bool) -> Self {
        self.wide = wide;
        self
    }
}

impl RenderOnce for Control {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { view, request, keep_data, target, lang, in_page, wide } = self;
        let (slot, label, ask) = if keep_data {
            ("uninstall", Word::Uninstall, Word::UninstallKeepAsk)
        } else {
            ("uninstall-all", Word::UninstallAll, Word::UninstallDeleteAsk)
        };
        let more = if keep_data { String::new() } else { format!(" · {}", Word::UninstallLoss.text(lang)) };
        let name = format!("{} · {target}{more}", label.text(lang));
        let confirm = if keep_data { Word::ConfirmKeepData } else { Word::ConfirmDeleteData };
        let confirm_name = format!("{} · {target}{more}", confirm.text(lang));
        let prompt = match (in_page, keep_data) {
            (true, _) => ask,
            (false, true) => Word::UninstallAsk,
            (false, false) => Word::UninstallAllAsk,
        };
        let state = window.use_keyed_state((ElementId::from(slot), "shown"), cx, |_, _| Shown::default());
        let disabled = request.is_none();
        let number = state.update(cx, |state, _| state.bind(request));
        let shown = state.downgrade();
        let button = Button::new((slot, number), label.shared(lang))
            .name(name).confirm(prompt.shared(lang)).confirm_name(confirm_name)
            .tone(Tone::Danger).style(ButtonStyle::Ghost).wide(wide).disabled(disabled)
            .when(in_page, Button::without_tooltip)
            .on_press(move |window, cx| {
                let Some(shown) = shown.upgrade() else { return };
                let sample = shown.update(cx, |state, _| state.menu.take());
                if sample.is_some_and(|sample| sample.check(window, cx) != MenuActivity::Idle) {
                    return;
                }
                let current = shown.read(cx);
                if current.number == number && let Some(request) = current.request.clone() {
                    view.try_update(cx, |view, cx| view.uninstall(request, window, cx));
                }
            });
        let pressed = state.clone();
        let touched = state.clone();
        div().flex().flex_none().max_w(relative(1.0)).when(wide, |row| row.w_full())
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button == MouseButton::Left {
                    let sample = MenuSample::take(window, cx);
                    touched.update(cx, |state, _| state.menu = Some(sample));
                }
            })
            .capture_key_down(move |event, window, cx| {
                let key = match event.keystroke.key.as_str() {
                    "enter" => Some("enter"),
                    "space" => Some("space"),
                    _ => None,
                };
                let held = event.is_held && key.is_some();
                let sample = key.filter(|_| !held).map(|_| MenuSample::take(window, cx));
                pressed.update(cx, |state, _| {
                    state.menu = sample.or_else(|| state.menu.take());
                    state.down = key.filter(|_| state.number == number && !held && !event.keystroke.modifiers.modified());
                });
                if held {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .capture_key_up(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                let down = state.update(cx, |state, _| state.down.take());
                if matches!(key, "enter" | "space") && down != Some(key) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child(button)
    }
}
