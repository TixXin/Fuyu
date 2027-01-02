use app_kernel::Status;
use app_kit::{Size, Theme, button::Button, drawer::Drawer, text::Text};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};

use super::FreshSettings;
use crate::{Word, card_state::state, fresh::{abilities, body, pages, try_update::TryUpdate}, spec::said_or_fallback};

impl FreshSettings {
    pub(in crate::fresh::plugins) fn installed_drawer(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let picked = self.shelf.peeked.as_deref().and_then(|id| {
            Some((self.known.facts.card(id)?, self.detail(id, theme, cx)?))
        });
        let title = picked.as_ref().map_or_else(|| Word::PluginDetails.shared(lang), |(_, sheet)| sheet.title.clone());
        let this = cx.weak_entity();
        let mut drawer = Drawer::new("plugin-detail", title, Word::Close.shared(lang), self.shelf.peeking && picked.is_some())
            .width(400.0)
            .on_close(move |_, cx| {
                this.try_update(cx, |this, cx| {
                    this.shelf.close_peek();
                    cx.notify();
                });
            });
        if let Some((card, sheet)) = picked {
            let fault = matches!(card.status, Status::Broken { .. }) || state(card).2.is_some();
            let (heading, info) = self.installed_head(card, fault, lang, cx);
            drawer = drawer.head(heading).child(info);
            if fault {
                let good = self.known.facts.shop.as_ref().and_then(|shop| shop.goods.iter().find(|good| good.id == card.plugin));
                if let Some(good) = good {
                    let notes = if good.can_update || good.version == card.version {
                        said_or_fallback(&good.notes, lang)
                    } else {
                        Default::default()
                    };
                    let heading = format!("{} · {}", Word::ShopNotes.text(lang), good.version);
                    drawer = drawer.children(Self::good_notices(good, lang))
                        .children((!notes.is_empty()).then(|| body::headed(heading.into(), Text::plain("notes", notes).size(Size::S), theme)))
                        .children(self.beta_toggle(good, lang, cx).map(body::flush));
                }
                let uses = match good.filter(|good| good.can_update) {
                    Some(good) => abilities::listed(good.needs.iter().map(String::as_str), good.runtime, lang),
                    None => abilities::listed(card.services.iter().map(|service| service.name.as_str()), card.runtime, lang),
                };
                let (to, page) = (cx.weak_entity(), pages::plugin_page(&card.plugin));
                let details = Button::new("open-plugin", Word::Trail.shared(lang)).on_press(move |window, cx| {
                    to.try_update(cx, |this, cx| this.enter(page.clone().into(), window, cx));
                });
                drawer = drawer.children(uses.map(|lines| body::headed(Word::Abilities.shared(lang), lines, theme)))
                    .children(self.plugin_services(card, theme, cx))
                    .child(div().flex().flex_wrap().gap(theme.space(Size::S))
                        .child(details)
                        .child(self.away_button(card, false, lang, cx)));
            } else {
                drawer = drawer.child(sheet.body);
            }
            if let Some(foot) = sheet.foot {
                drawer = drawer.foot(foot);
            }
        }
        div().absolute().child(drawer).into_any_element()
    }
}
