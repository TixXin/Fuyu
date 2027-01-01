use app_kit::{
    Amount, Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    progress::Progress,
    stack::{Fill, Stack},
    text::Text,
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div};

use crate::{
    Because, Better, Good, Mate,
    fresh::{FreshSettings, body::headed, plugins::views::say},
    spec::said,
};

const MEGABYTE: f64 = 1_048_576.0;
const NAMED: usize = 3;

pub(in crate::fresh) fn megabytes(size: u64) -> String {
    format!("{:.1} MB", (size as f64 / MEGABYTE).max(0.1))
}

fn named(mates: &[&Mate], lang: Lang) -> String {
    let names: Vec<_> = mates.iter().take(NAMED).map(|mate| said(&mate.title, lang).to_string()).collect();
    let all = names.join(if lang == Lang::Zh { "、" } else { ", " });
    match (mates.len() > NAMED, lang) {
        (false, _) => all,
        (true, Lang::Zh) => format!("{all}等 {} 个", mates.len()),
        (true, Lang::En) => format!("{all} and {} more", mates.len() - NAMED),
    }
}

/// Whose work comes along besides the plugin's own maker's. Official ones need no asking.
fn strangers(good: &Good) -> Vec<&Mate> {
    good.company.mates().filter(|mate| !mate.official && mate.publisher != good.publisher).collect()
}

pub(in crate::fresh) fn asks_about(good: &Good, lang: Lang) -> Option<SharedString> {
    let strangers = strangers(good);
    if strangers.is_empty() {
        return None;
    }
    let who = named(&strangers, lang);
    Some(match lang {
        Lang::Zh => format!("还会装别人做的{who}，继续"),
        Lang::En => format!("Also installs {who} by others. Go on"),
    }.into())
}

pub(in crate::fresh) fn whole_size(good: &Good, lang: Lang) -> SharedString {
    let own = megabytes(good.size);
    let more: u64 = good.company.mates().map(|mate| mate.size).sum();
    if more == 0 {
        return own.into();
    }
    let all = megabytes(good.size + more);
    match lang {
        Lang::Zh => format!("共 {all}"),
        Lang::En => format!("{all} in all"),
    }.into()
}

pub(super) fn under_way(good: &Good, lang: Lang) -> Option<(SharedString, f64)> {
    let (done, all) = good.bundle?;
    let words = match lang {
        Lang::Zh => format!("正在一起装，{done}/{all}"),
        Lang::En => format!("Installing together, {done} of {all}"),
    };
    Some((words.into(), done as f64 / all.max(1) as f64))
}

pub(super) fn still_missing(good: &Good, lang: Lang) -> Option<SharedString> {
    let missing: Vec<_> = good.company.mates().collect();
    if good.installed.is_none() || good.bundle.is_some() || missing.is_empty() {
        return None;
    }
    let names = named(&missing, lang);
    Some(match lang {
        Lang::Zh => format!("还缺{names}，点开装齐"),
        Lang::En => format!("{names} still missing. Open to install"),
    }.into())
}

pub(super) fn bundle_line(good: &Good, lang: Lang) -> Option<AnyElement> {
    let (words, part) = under_way(good, lang)?;
    Some(Stack::new("bundle").gap(Size::Xs)
        .child(Text::plain("words", words.clone()).size(Size::S).paint(Tone::Info))
        .child(Progress::new("progress", words, Amount::Value(part)).size(Size::S))
        .into_any_element())
}

impl FreshSettings {
    pub(super) fn kin(&self, good: &Good, lang: Lang) -> Option<SharedString> {
        let goods = || self.known.facts.shop.iter().flat_map(|shop| &shop.goods);
        if let Some(head) = &good.part_of {
            let words = goods().find(|one| one.id == *head).map(|one| &one.title).or_else(|| self.known.facts.card(head).map(|card| &card.title));
            let title = words.map_or_else(|| head.clone().into(), |words| said(words, lang));
            return Some(match lang {
                Lang::Zh => format!("「{title}」的子插件"),
                Lang::En => format!("Part of {title}"),
            }.into());
        }
        let parts = goods().filter(|one| one.part_of.as_deref() == Some(&*good.id) && one.publisher == good.publisher).count();
        (parts > 0).then(|| match lang {
            Lang::Zh => format!("含 {parts} 个子插件"),
            Lang::En => format!("{parts} parts"),
        }.into())
    }

    fn mate_line(mate: &Mate, lang: Lang, theme: &Theme) -> AnyElement {
        let why = match mate.because {
            Because::Head => say(lang, ("主插件", "Main plugin")),
            Because::Part => say(lang, ("子插件", "Part")),
            Because::Needed => say(lang, ("没有它用不了", "Cannot work without it")),
        };
        let from = if mate.official { String::new() } else { format!(" · {}", mate.publisher) };
        div().w_full().flex().items_center().gap(theme.space(Size::S))
            .child(Text::plain("title", said(&mate.title, lang)).size(Size::S).grow(true).lines(1))
            .child(Text::plain("why", format!("{why}{from} · {}", megabytes(mate.size))).size(Size::Xs).paint(Tone::Dim))
            .into_any_element()
    }

    /// What is installed along with a plugin, or what is still missing of it once it is there.
    pub(in crate::fresh) fn comes_along(&self, good: &Good, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let here = good.installed.is_some();
        let lines: Vec<_> = good.company.mates().map(|mate| {
            div().id(SharedString::from(format!("mate-{}", mate.id))).w_full().child(Self::mate_line(mate, lang, theme)).into_any_element()
        }).collect();
        let lacking = (!good.company.lacking.is_empty()).then(|| {
            let names = good.company.lacking.join(", ");
            Text::plain("lacking", match lang {
                Lang::Zh => format!("它离不开的 {names}，市场里还没有插件提供，装上也用不了"),
                Lang::En => format!("It cannot work without {names}, and no plugin in the market offers that yet"),
            }).size(Size::S).paint(Tone::Warn).lines(3).into_any_element()
        });
        if lines.is_empty() || good.bundle.is_some() {
            return lacking;
        }
        let fill = here.then(|| {
            let (this, id) = (cx.weak_entity(), good.id.clone());
            let words = say(lang, ("装齐", "Install the rest"));
            div().flex().child(Button::new("fill-up", words).style(ButtonStyle::Primary).size(Size::S).on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.source.fill_up(&id);
                    this.reload(cx);
                });
            })).into_any_element()
        });
        let title = if here { say(lang, ("还缺这些", "Still missing")) } else { say(lang, ("会一起装", "Comes with")) };
        let list = Stack::new("mates").fill(Fill::Sunken).padded(Size::L).gap(Size::S).children(lacking).children(lines).children(fill);
        Some(headed(title, list, theme))
    }

    fn better_line(&self, at: usize, better: &Better, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let (id, title) = better.from.as_ref()?;
        let goods = self.known.facts.shop.iter().flat_map(|shop| &shop.goods);
        let put = goods.into_iter().find(|good| good.id == *id).and_then(|good| self.put_button(good, lang, cx));
        let about = div().flex_1().min_w_0().flex().flex_col()
            .child(Text::plain("title", said(title, lang)).size(Size::S).lines(1))
            .child(Text::plain("why", said(&better.why, lang)).size(Size::Xs).paint(Tone::Dim).lines(2));
        Some(div().id(("better", at)).w_full().flex().items_center().gap(theme.space(Size::S)).child(about)
            .children(put.map(|put| div().flex_none().child(put.size(Size::S)))).into_any_element())
    }

    pub(in crate::fresh) fn goes_well_with(&self, good: &Good, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lines: Vec<_> = good.company.better.iter().filter(|better| !better.here).enumerate()
            .filter_map(|(at, better)| self.better_line(at, better, theme, cx)).collect();
        if lines.is_empty() {
            return None;
        }
        let list = Stack::new("better").fill(Fill::Sunken).padded(Size::L).gap(Size::M).children(lines);
        Some(headed(say(theme.lang, ("配合使用", "Goes well with")), list, theme))
    }

    /// What of a plugin's company is missing, on the page of the installed plugin.
    pub(in crate::fresh) fn company_of(&self, plugin: &str, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let good = self.known.facts.shop.iter().flat_map(|shop| &shop.goods).find(|good| good.id == plugin && good.installed.is_some());
        good.into_iter().flat_map(|good| [self.comes_along(good, theme, cx), self.goes_well_with(good, theme, cx)]).flatten().collect()
    }
}
