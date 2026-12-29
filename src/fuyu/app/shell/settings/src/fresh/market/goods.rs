use std::sync::Arc;

use app_kit::{
    Lang, Ring, Size, Theme, Tone, badge::Badge, button::{Button, ButtonStyle}, entry::{Entry, Shape},
    icon::{Icon, IconSource}, stack::Stack, text::Text, toggle::Toggle, unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};

use super::notes::is_barred;
use crate::{
    Word, fresh::{FreshSettings, before::Before, pages, plugins::views::{View, say}}, shop::{Going, Good},
    spec::said,
};

impl FreshSettings {
    pub(super) fn good_cell(&self, good: &Good, view: View, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let title = said(&good.title, lang);
        let shape = if view == View::Cards { Shape::Tile } else { Shape::Compact };
        let chosen = self.market.opened.as_deref() == Some(good.id.as_str());
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let mut entry = Entry::new(SharedString::from(good.id.clone()), title.clone())
            .shape(shape)
            .selected(view == View::Split && chosen)
            .icon(good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into())))
            .note(said(&good.summary, lang))
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.market.opened = Some(id.clone());
                    this.market.peeking = view != View::Split;
                    cx.notify();
                });
            });
        if !good.official && view != View::Split {
            entry = entry.badge(Word::ShownCommunity.shared(lang), Tone::Accent);
        }
        if good.hitch.is_some() || good.moved.is_some() {
            entry = entry.badge(Word::NotDone.shared(lang), Tone::Warn);
        } else if self.node_blocked(good) {
            entry = entry.badge(say(lang, ("不支持", "Unsupported")), Tone::Warn);
        }
        if view == View::Split {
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
        entry = match self.put_button(good, lang, cx) {
            Some(button) => entry.after(button.size(Size::S)),
            None => entry.after(Text::plain("installed", Word::ShopInstalled.shared(lang)).size(Size::S).paint(Tone::Dim)),
        };
        entry.into_any_element()
    }

    fn good_settings(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Button {
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let name = format!("{}: {}", said(&good.title, lang), Word::PluginSettings.text(lang));
        Button::icon_only("open", "settings", name).style(ButtonStyle::Ghost).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.enter(pages::plugin_page(&id).into(), window, cx));
        })
    }

    pub(super) fn cancel_button(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Button> {
        let cancellable = matches!(good.going, Some(Going::Waiting | Going::Downloading(_)))
            || (good.going.is_none() && self.market.cancels.contains_key(&good.id));
        if !cancellable {
            return None;
        }
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let cancel_word = say(lang, ("取消", "Cancel"));
        Some(Button::new("cancel-put", cancel_word.clone())
            .name(format!("{}: {cancel_word}", said(&good.title, lang)))
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .on_press(move |_, cx| {
                let id = id.clone();
                let _ = this.update(cx, |this, cx| this.cancel_in_market(id, cx));
            }))
    }

    pub(in crate::fresh) fn put_button(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Button> {
        let word = match (&good.installed, good.can_update) {
            (None, _) => Word::ShopInstall,
            (Some(_), true) => Word::ShopUpdate,
            (Some(_), false) if self.is_node_missing_for(&good.id) && self.source.node_manager().is_some() => {
                let unsupported = self.node_blocked(good);
                let this = cx.weak_entity();
                let label = say(lang, ("准备 Node", "Prepare Node"));
                return Some(Button::new("prepare-node", label.clone())
                    .name(format!("{}: {label}", said(&good.title, lang)))
                    .style(ButtonStyle::Primary)
                    .busy(self.market.node.busy)
                    .disabled(unsupported)
                    .on_press(move |_, cx| {
                        let _ = this.update(cx, |this, cx| this.prepare_node(cx));
                    }));
            }
            (Some(_), false) => return None,
        };
        let word = match good.going {
            Some(Going::Downloading(_)) => Word::GoingDownloading,
            Some(Going::Installing) => Word::GoingInstalling,
            _ => word,
        };
        let (this, plugin, also_moved) = (cx.weak_entity(), good.id.clone(), good.moved.is_some());
        Some(Button::new("put", word.shared(lang))
            .name(format!("{}: {}", said(&good.title, lang), word.text(lang)))
            .style(if good.can_update { ButtonStyle::Primary } else { ButtonStyle::Plain })
            .busy(good.going.is_some() || self.busy.contains_key(&good.id))
            .disabled(self.node_blocked(good) || is_barred(good))
            .when(also_moved, |button| button.confirm(Word::ShopUpdateMoved.shared(lang)))
            .on_press(move |_, cx| {
                let id = plugin.clone();
                let _ = this.update(cx, |this, cx| this.put_in_market(id, also_moved, cx));
            }))
    }

    pub(super) fn good(&self, good: &Good, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = said(&good.title, lang);
        let colors = theme.colors;
        let versions = match &good.installed {
            Some(installed) if good.can_update => format!("{installed} → {}", good.version),
            Some(installed) => installed.clone(),
            None => good.version.clone(),
        };
        let from = if good.official { Word::ShopOfficial.shared(lang) } else { good.publisher.clone().into() };
        let heading = Stack::new("heading").across().wrap(true).gap(Size::S)
            .child(Text::plain("title", title.clone()).bold(true))
            .child(Badge::text(Word::runtime(good.runtime).shared(lang)).paint(Tone::Dim))
            .child(Text::plain("version", format!("{from} · {versions}")).size(Size::Xs).paint(Tone::Dim))
            .children((good.installed.is_some() && !good.can_update).then(|| Badge::text(Word::ShopInstalled.shared(lang)).paint(Tone::Good)));
        let about = Stack::new("about").gap(Size::Xs)
            .child(heading)
            .child(Text::plain("summary", said(&good.summary, lang)).size(Size::S).paint(Tone::Dim).lines(2))
            .children(self.good_notices_for(good, lang));
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let icon = good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into()));
        let open = div()
            .id(SharedString::from(format!("good-open-{}", good.id)))
            .role(Role::Button)
            .aria_label(format!("{title}: {}", Word::PluginDetails.text(lang)))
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
            .on_click(move |_, _, cx| {
                let _ = this.update(cx, |this, cx| {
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
            .child(div().flex_none().ml_auto().flex().items_center().gap(theme.space(Size::Xs)).children(self.cancel_button(good, lang, cx)).children(self.put_button(good, lang, cx)).children(settings));
        Stack::new(SharedString::from(good.id.clone())).name(title).padded(Size::M).child(line).into_any_element()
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
