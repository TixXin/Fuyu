use std::sync::Arc;

use app_kit::{
    Lang, Reached, Ring, Size, Theme, Tone, badge::Badge, button::{Button, ButtonStyle}, entry::{Entry, Shape},
    icon::{Icon, IconSource}, stack::Stack, text::Text, toggle::Toggle, unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div,
};

use super::{moved_word, target, versions};
use crate::{
    Word, fresh::{FreshSettings, before::Before, pages, plugins::views::View}, shop::Good,
    spec::said,
};

fn with_publisher(mut info: String, good: &Good) -> String {
    if !good.publisher.is_empty() {
        info.push_str(" · ");
        info.push_str(&good.publisher);
    }
    info
}

impl FreshSettings {
    pub(super) fn row_number(&self, good: &Good, lang: Lang) -> String {
        let at = self.known.facts.shop.as_ref().and_then(|shop| shop.goods.iter().position(|item| std::ptr::eq(item, good)));
        format!("{} {}", Word::MarketRow.text(lang), at.unwrap_or_default() + 1)
    }

    pub(super) fn repeated(&self, good: &Good) -> bool {
        self.known.facts.shop.as_ref().is_some_and(|shop| {
            shop.goods.iter().any(|other| other.id == good.id && !std::ptr::eq(other, good))
        })
    }

    pub(super) fn good_name(&self, good: &Good, lang: Lang) -> SharedString {
        let title = said(&good.title, lang);
        let twins = self.known.facts.shop.as_ref().is_some_and(|shop| {
            shop.goods.iter().any(|other| !std::ptr::eq(other, good) && match lang {
                Lang::Zh => other.title.zh == good.title.zh,
                Lang::En => other.title.en == good.title.en,
            })
        });
        if twins { target(good, lang) } else { title }
    }

    fn duplicate_listing(&mut self, id: &str, lang: Lang, cx: &mut Context<Self>) -> bool {
        let Some(shop) = &self.known.facts.shop else { return false };
        if shop.goods.iter().filter(|good| good.id == id).nth(1).is_none() {
            return false;
        }
        self.say_problem_of(id, Word::MarketDuplicate, Word::MarketConflict.text(lang), cx);
        true
    }

    fn row_key(&self, good: &Good, lang: Lang) -> (SharedString, SharedString) {
        let target = self.good_name(good, lang);
        if self.repeated(good) {
            let number = self.row_number(good, lang);
            (format!("duplicate-{number}").into(), format!("{target} · {number}").into())
        } else {
            (good.id.clone().into(), target)
        }
    }

    pub(in crate::fresh::market) fn good_cell(&self, good: &Good, view: View, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let title = said(&good.title, lang);
        let shape = if view == View::Cards { Shape::Tile } else { Shape::Compact };
        let chosen = self.market.opened.as_deref() == Some(good.id.as_str());
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let (key, name) = self.row_key(good, lang);
        let width = self.list_width.now();
        let column = width / view.columns(width) as f32;
        let summary = said(&good.summary, lang);
        let maker = if good.official { Word::ShopOfficial.text(lang) } else { Word::ShownCommunity.text(lang) };
        let note: SharedString = if let Some(moved) = good.moved {
            let source = with_publisher(maker.to_owned(), good);
            let sep = if column >= 360.0 { " · " } else { "\n" };
            format!("{} · {}{sep}{source}", moved_word(moved).text(lang), versions(good)).into()
        } else {
            let now = super::super::company::under_way(good, lang).map(|(words, _)| words);
            match (now.or_else(|| super::super::company::still_missing(good, lang)), self.kin(good, lang)) {
                (Some(words), _) => words,
                (None, Some(kin)) => format!("{maker} · {kin} · {summary}").into(),
                (None, None) => format!("{maker} · {summary}").into(),
            }
        };
        let roomy = view == View::Compact && column >= 360.0;
        let title = if view == View::Compact && column >= 290.0 && good.moved.is_some() {
            let info = if roomy { with_publisher(versions(good), good) } else { versions(good) };
            format!("{title} · {info}").into()
        } else {
            title
        };
        let runtime = if view == View::Cards { Word::runtime(good.runtime).text(lang) } else { Word::runtime_brief(good.runtime) };
        let mut entry = Entry::new(key, title)
            .name(name)
            .badge(runtime, Tone::Dim)
            .shape(shape)
            .selected(view == View::Split && chosen)
            .icon(good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into())))
            .note(note)
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.duplicate_listing(&id, lang, cx) {
                        return;
                    }
                    this.market.pending_peek = false;
                    this.market.opened = Some(id.clone());
                    this.market.peeking = view != View::Split;
                    cx.notify();
                });
            });
        if roomy && !good.official {
            entry = entry.badge(Word::ShownCommunity.shared(lang), Tone::Accent);
        }
        if view == View::Split {
            let offer = self.known.market_row(good).and_then(|row| row.offer);
            if let Some(blocked) = self.blocked_reason(good, false, &offer) {
                entry = entry.badge(blocked.shared(lang), Tone::Warn);
            } else if let Some(moved) = good.moved {
                entry = entry.badge(moved_word(moved).shared(lang), Tone::Warn);
            } else if good.hitch.is_some() {
                entry = entry.badge(Word::MarketUnavailable.shared(lang), Tone::Warn);
            }
            if good.can_update {
                entry = entry.after(Badge::new(app_kit::badge::BadgeKind::Dot).paint(Tone::Accent));
            }
            return entry.into_any_element();
        }
        if view == View::Cards && good.installed.is_some() && self.has_plugin_page(&good.id) {
            entry = entry.after(self.good_settings(good, lang, cx));
        }
        if let Some(cancel) = self.cancel_button(good, lang, cx) {
            entry = entry.after(cancel);
        }
        entry = match self.offer_control(good, Some(view), lang, cx) {
            Some(button) => entry.after(button.size(Size::S)),
            None => entry.after(Text::plain("installed", Word::ShopInstalled.shared(lang)).size(Size::S).paint(Tone::Dim)),
        };
        entry.into_any_element()
    }

    fn good_settings(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Button {
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let name = format!("{}: {}", self.good_name(good, lang), Word::PluginSettings.text(lang));
        Button::icon_only("open", "settings", name).style(ButtonStyle::Ghost).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.enter(pages::plugin_page(&id).into(), window, cx));
        })
    }

    pub(in crate::fresh::market) fn good(&self, good: &Good, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = said(&good.title, lang);
        let colors = theme.colors;
        let versions = match &good.installed {
            Some(_) if good.can_update => versions(good),
            Some(installed) => installed.clone(),
            None => good.version.clone(),
        };
        let from = if good.official { Word::ShopOfficial.shared(lang) } else { good.publisher.clone().into() };
        let heading = Stack::new("heading").across().wrap(true).gap(Size::S)
            .child(Text::plain("title", title.clone()).bold(true))
            .child(Badge::text(Word::runtime(good.runtime).shared(lang)).paint(Tone::Dim))
            .children(self.kin(good, lang).map(|kin| Badge::text(kin).paint(Tone::Dim)))
            .child(Text::plain("version", format!("{from} · {versions}")).size(Size::Xs).paint(Tone::Dim))
            .children((good.installed.is_some() && !good.can_update).then(|| Badge::text(Word::ShopInstalled.shared(lang)).paint(Tone::Good)));
        let about = Stack::new("about").gap(Size::Xs)
            .child(heading)
            .child(Text::plain("summary", said(&good.summary, lang)).size(Size::S).paint(Tone::Dim).lines(2))
            .children(self.good_notices_for(good, lang));
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let icon = good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into()));
        let (key, name) = self.row_key(good, lang);
        let open = div()
            .id("good-open")
            .role(Role::Button)
            .aria_label(format!("{name}: {}", Word::PluginDetails.text(lang)))
            .tab_index(0)
            .tab_stop(app_kit::lively(cx))
            .flex_1()
            .min_w(unit(230.0))
            .px(theme.space(Size::S))
            .py(theme.space(Size::Xs))
            .rounded(unit(Entry::ROUND))
            .ring(theme)
            .cursor_pointer()
            .hover(move |style| style.bg(colors.hover.opacity(0.5)))
            .on_activate(move |_, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.duplicate_listing(&id, lang, cx) {
                        return;
                    }
                    this.market.pending_peek = false;
                    this.market.opened = Some(id.clone());
                    this.market.peeking = true;
                    cx.notify();
                });
            })
            .flex()
            .items_center()
            .gap(theme.space(Size::L))
            .child(Icon::new(icon).size(Size::Xl).paint(Tone::Accent))
            .child(div().flex_1().min_w_0().child(about));
        let settings = (good.installed.is_some() && self.has_plugin_page(&good.id)).then(|| self.good_settings(good, lang, cx));
        let line = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::L))
            .child(open)
            .child(div().flex_none().ml_auto().flex().items_center().gap(theme.space(Size::Xs)).children(self.cancel_button(good, lang, cx)).children(self.offer_control(good, Some(View::List), lang, cx)).children(settings));
        Stack::new(key).name(name).padded(Size::M).child(line).into_any_element()
    }

    pub(in crate::fresh) fn beta_toggle(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Toggle> {
        (good.installed.is_some() && (good.beta || good.has_beta)).then(|| {
            let (this, plugin) = (cx.weak_entity(), good.id.clone());
            Toggle::new("beta", Word::ShopBeta.shared(lang), good.beta).hint(Word::ShopBetaHelp.shared(lang)).on_change(move |on, _, cx| {
                let plugin = plugin.clone();
                let _ = this.update(cx, |this, cx| {
                    if let Some(good) = Arc::make_mut(&mut this.known.facts).shop.as_mut().and_then(|shop| shop.goods.iter_mut().find(|good| good.id == plugin)) {
                        good.beta = on;
                    }
                    this.changes += 1;
                    let before = Before::Market { beta_of: Some(plugin.clone()), on: !on };
                    this.remember(format!("market/beta {plugin}").into(), Word::ShopBeta.shared(lang), Some(before), cx);
                    this.send(Box::new(move |source| source.take_betas(&plugin, on).map(|()| None)), cx);
                    this.reload(cx);
                });
            })
        })
    }
}
