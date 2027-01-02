mod look;
mod uninstall;

pub(super) use uninstall::{PageArrival, Uninstalls};

use app_kernel::{ServicePhase, Status};
use app_kit::{
    Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    icon::Icon,
    stack::{Fill, Stack},
    text::Text,
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div};

use super::{FreshSettings, abilities, body::headed, pages, plugins::{switch::Switch, views::say}};
use crate::{Card, Word, spec::said};

impl FreshSettings {
    fn plugin_update(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let target = super::detail::Target::read(self, &card.plugin);
        let Some(good) = target.update_for(card) else {
            return target.issue.filter(|word| *word == Word::DetailDuplicate)
                .map(|word| Text::plain("update-conflict", word.shared(lang)).size(Size::S).paint(Tone::Warn).into_any_element());
        };
        let notes = crate::spec::said_or_fallback(&good.notes, lang);
        let notices = Self::good_notices(good, lang);
        let words = div().flex_1().min_w_0().flex().flex_col().gap(theme.space(Size::Xs))
            .child(div().flex().flex_wrap().items_center().gap(theme.space(Size::S))
                .child(Text::plain("new", Word::PluginNew.text(lang).replace("{}", &good.version)).bold(true))
                .child(Badge::text(Word::runtime(good.runtime).shared(lang)).paint(Tone::Dim)))
            .child(target.comparison(theme, false))
            .children(notices)
            .children((!notes.is_empty()).then(|| Text::plain("notes", notes).size(Size::S).paint(Tone::Dim).lines(4)));
        let line = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::L))
            .child(Icon::new("arrow-up-from-line").size(Size::L).paint(Tone::Accent)).child(words)
            .children(target.actionable().and_then(|good| self.put_button(good, lang, cx)));
        Some(Stack::new("update").fill(Fill::Card).padded(Size::L).child(target.bind("inline-offer", line, cx)).into_any_element())
    }

    pub(super) fn plugin_services(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let mut told = std::collections::HashSet::new();
        let rows: Vec<_> = card.services.iter().filter(|service| service.phase != ServicePhase::Ready).filter_map(|service| {
            let key = match &service.provider {
                Some(id) => format!("provider-{id}"),
                None => format!("service-{}", service.name),
            };
            if !told.insert(key.clone()) {
                return None;
            }
            let partner = service.provider.as_deref().and_then(|id| self.known.facts.card(id));
            let name = abilities::partner_name(&service.name, partner.map(|card| said(&card.title, lang)), lang)?;
            if partner.is_none() && !told.insert(name.to_string()) {
                return None;
            }
            let (word, tone) = match service.phase {
                ServicePhase::Ready | ServicePhase::Starting => (Word::StateStarting, Tone::Info),
                ServicePhase::Missing => (Word::PartnerNone, Tone::Dim),
                ServicePhase::Off => (Word::PartnerOff, Tone::Dim),
                ServicePhase::Failed => (Word::ServiceFailed, Tone::Danger),
            };
            let switch = partner.map(|partner| Switch::new(self, partner, lang));
            let start = switch.as_ref().and_then(|switch| switch.partner(self, card, service, &cx.weak_entity()));
            let description = match (partner, &switch) {
                (Some(partner), Some(switch)) => {
                    format!("{} · {} · {}", partner.plugin, Word::runtime(partner.runtime).text(lang), switch.description).into()
                }
                _ => word.shared(lang),
            };
            let open = partner.map(|partner| {
                let (this, page) = (cx.weak_entity(), pages::plugin_page(&partner.plugin));
                Button::new("open", Word::ServiceOpen.shared(lang)).name(format!("{} · {name} · {description}", Word::ServiceOpen.text(lang))).style(ButtonStyle::Ghost).size(Size::S).on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(page.clone().into(), window, cx));
                })
            });
            Some(div().id(SharedString::from(key)).w_full().flex().flex_col().gap(theme.space(Size::Xs))
                .child(Text::plain("name", name).lines(2))
                .child(Text::plain("state", description).size(Size::S).paint(tone).lines(3))
                .child(div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::Xs)).children(open).children(start)))
        }).collect();
        (!rows.is_empty()).then(|| headed(Word::PluginNeeds.shared(lang), Stack::new("services").fill(Fill::Card).padded(Size::L).gap(Size::M).children(rows), theme))
    }

    pub(super) fn plugin_about(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .children(self.plugin_look(card, theme, cx))
            .children(self.plugin_services(card, theme, cx))
            .children(abilities::listed(card.services.iter().map(|service| service.name.as_str()), card.runtime, theme.lang)
                .map(|lines| headed(Word::Abilities.shared(theme.lang), lines, theme)))
            .child(self.plugin_traces(card, theme, cx))
            .child(self.plugin_away(card, theme, cx))
            .into_any_element()
    }

    pub(super) fn plugin_off(card: &Card, theme: &Theme) -> Option<AnyElement> {
        if !card.settings || !matches!(card.status, Status::Off { why: Some(app_kernel::Why::User) }) || !app_kernel::supports_runtime(card.runtime) {
            return None;
        }
        let note = say(theme.lang, ("改动会在插件下次启动时生效。", "Changes take effect the next time this plugin starts."));
        Some(div().w_full()
            .child(Text::plain("off", note).size(Size::S).paint(Tone::Dim))
            .into_any_element())
    }

    pub(super) fn plugin_news(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        self.plugin_update(card, theme, cx)
    }
}
