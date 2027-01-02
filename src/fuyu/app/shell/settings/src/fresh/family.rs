use app_kit::{
    Size, Theme, Tone,
    button::{Button, ButtonStyle},
    entry::{Entry, Shape},
    stack::{Fill, Stack},
    text::Text,
};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{FreshSettings, body::headed, pages, plugins::{switch::Switch, views::say}, try_update::TryUpdate};
use crate::{Card, Good, Word, card_state::state, spec::said};

impl FreshSettings {
    fn goes_to(&self, plugin: &str, cx: &Context<Self>) -> impl Fn(&mut Window, &mut App) + 'static {
        let (this, plugin) = (cx.weak_entity(), plugin.to_owned());
        move |window, cx| {
            this.try_update(cx, |this, cx| this.enter(pages::plugin_page(&plugin).into(), window, cx));
        }
    }

    fn part_row(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = said(&card.title, lang);
        let switch = Switch::new(self, card, lang);
        let (mut word, mut tone, why) = state(card);
        if switch.status == Word::StatePaused {
            (word, tone) = (Word::StatePaused, switch.tone);
        }
        let quiet = matches!(word, Word::StateRunning | Word::StateIdle | Word::StateOff);
        let note = why.filter(|why| !why.is_empty()).map_or_else(|| said(&card.summary, lang), |why| why.to_owned().into());
        let mut parts = vec![title.to_string()];
        if !card.official {
            parts.push(self.known.facts.maker_of(card).text(lang).to_owned());
        }
        if !quiet {
            parts.push(word.text(lang).to_owned());
        }
        if !note.is_empty() {
            parts.push(note.to_string());
        }
        let mut entry = Entry::new(SharedString::from(format!("part-{}", card.plugin)), title)
            .name(parts.join(" · "))
            .shape(Shape::Row)
            .icon(card.icon.clone().unwrap_or_else(|| "puzzle".into()))
            .note(note)
            .on_press(self.goes_to(&card.plugin, cx));
        if !card.official {
            entry = entry.badge(self.known.facts.maker_of(card).shared(lang), Tone::Accent);
        }
        if !quiet {
            entry = entry.badge(word.shared(lang), tone);
        }
        entry.after(switch.toggle(&cx.weak_entity())).into_any_element()
    }

    fn more_row(&self, good: &Good, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let mut entry = Entry::new(SharedString::from(format!("more-{}", good.id)), said(&good.title, lang))
            .shape(Shape::Row)
            .icon(good.icon.clone().unwrap_or_else(|| "puzzle".into()))
            .note(said(&good.summary, lang));
        if !good.official {
            entry = entry.badge(Word::ShownCommunity.shared(lang), Tone::Accent);
        }
        if let Some(put) = self.put_button(good, lang, cx) {
            entry = entry.after(put);
        }
        entry.into_any_element()
    }

    pub(super) fn family(&self, plugin: &str, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (lang, facts) = (theme.lang, &self.known.facts);
        let mut parts: Vec<&Card> = facts.parts_of(plugin).collect();
        parts.sort_by_cached_key(|card| (matches!(card.status, app_kernel::Status::NotNeeded), self.spelling.order(&said(&card.title, lang), lang)));
        let goods = || facts.shop.iter().flat_map(|shop| &shop.goods);
        let coming: Vec<&str> = goods().filter(|good| good.id == plugin).flat_map(|good| good.company.mates()).map(|mate| mate.id.as_str()).collect();
        let more: Vec<&Good> = goods().filter(|good| good.part_of.as_deref() == Some(plugin) && facts.card(&good.id).is_none() && !coming.contains(&good.id.as_str())).collect();
        if parts.is_empty() && more.is_empty() {
            return None;
        }
        let mut lines: Vec<AnyElement> = parts.into_iter().map(|card| self.part_row(card, theme, cx)).collect();
        if !more.is_empty() {
            let words = say(lang, ("市场里还有", "More in the market"));
            lines.push(Text::plain("more", words).size(Size::S).paint(Tone::Dim).into_any_element());
            lines.extend(more.into_iter().map(|good| self.more_row(good, theme, cx)));
        }
        let list = Stack::new("family").fill(Fill::Card).padded(Size::S).gap(Size::Xs).children(lines);
        Some(headed(say(lang, ("子插件", "Parts")), list, theme))
    }

    pub(super) fn head_link(&self, plugin: &str, part_of: Option<&str>, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (lang, id) = (theme.lang, part_of?);
        let facts = &self.known.facts;
        let head = facts.card(id);
        let good = || facts.shop.as_ref()?.goods.iter().find(|good| good.id == id);
        let title = head.map(|card| said(&card.title, lang)).or_else(|| good().map(|good| said(&good.title, lang)));
        let title = title.unwrap_or_else(|| id.to_owned().into());
        let comes = head.is_none() && facts.shop.iter().flat_map(|shop| &shop.goods).filter(|good| good.id == plugin)
            .any(|good| good.company.before.iter().any(|mate| mate.id == id));
        let words = match (head, lang) {
            (None, app_kit::Lang::Zh) if comes => format!("「{title}」的子插件，安装时会先装上它"),
            (None, app_kit::Lang::En) if comes => format!("Part of {title}, which is installed first"),
            (Some(_), app_kit::Lang::Zh) => format!("「{title}」的子插件，跟着它一起开关"),
            (Some(_), app_kit::Lang::En) => format!("Part of {title}; it runs only while that is on"),
            (None, app_kit::Lang::Zh) => format!("「{title}」的子插件，先装上它才能用"),
            (None, app_kit::Lang::En) => format!("Part of {title}; install that first"),
        };
        let open = head.filter(|_| plugin != id).map(|_| {
            Button::new("head", title.clone()).style(ButtonStyle::Ghost).size(Size::S).icon("chevron-right").on_press(self.goes_to(id, cx))
        });
        let line = div().w_full().flex().items_center().gap(theme.space(Size::S))
            .child(Text::plain("part-of", words).size(Size::S).paint(Tone::Dim).grow(true).lines(2))
            .children(open.map(|open| div().flex_none().child(open)));
        Some(line.into_any_element())
    }
}
