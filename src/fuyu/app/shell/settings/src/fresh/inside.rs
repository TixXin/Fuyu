use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    entry::Entry,
    icon::Icon,
    stack::{Fill, Stack},
    text::Text,
    unit,
};
use app_shell_core::settings::{FadePreset, LookSettings, PRESETS};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div};

use super::{FreshSettings, pages};
use crate::{Word, island_keys};

fn is_own(look: &LookSettings, key: &str) -> bool {
    match key {
        "look/opacity" => (look.opacity - look.material().usual_opacity()).abs() > f64::EPSILON,
        "look/shade" | "look/base" | "look/ink" | "look/accent" | "look/accent_from_system" => !PRESETS.iter().any(|preset| look.wears(preset)),
        "look/fade_start" | "look/fade_end" | "look/fade_floor" | "look/fade_curve" => look.fade && !FadePreset::ALL.into_iter().any(|preset| look.fades_like(preset)),
        "look/fade_toward" | "look/fade_color" | "look/fade_bar" => look.fade,
        _ => true,
    }
}

impl FreshSettings {
    fn own_changes(&self, page: &str) -> usize {
        self.panels.changed_on(page).filter(|key| is_own(&self.known.look.shown, key)).count()
    }

    fn changed_words(&self, page: &str, lang: Lang) -> Option<String> {
        let count = self.own_changes(page);
        (count > 0).then(|| Word::MoreChanged.text(lang).replace("{}", &count.to_string()))
    }

    fn link_note(&self, page: &str, lang: Lang) -> Option<String> {
        let counted = |word: Word, count: usize| (count > 0).then(|| word.text(lang).replace("{}", &count.to_string()));
        match page {
            pages::GESTURES | super::open_apps::PAGE => self.way_now(page, lang).or_else(|| (page == pages::GESTURES).then(|| Word::NoteGestures.text(lang).to_owned())),
            pages::WINDOW_KEYS => Some(Word::NoteWindowKeys.text(lang).to_owned()),
            pages::SOURCES => counted(Word::NoteSources, self.known.notices.source_count()),
            pages::PLUGIN_KEYS => counted(Word::NotePluginKeys, self.known.facts.commands.iter().filter(|one| one.plugin != island_keys::OWNER).count()),
            _ => None,
        }
    }

    pub(super) fn topic_links(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let mut rows = pages::inside(&self.at)
            .map(|(id, icon, word, _)| (id, icon, word, self.link_note(id, lang)))
            .filter(|(id, _, _, note)| note.is_some() || !matches!(*id, pages::SOURCES | pages::PLUGIN_KEYS))
            .peekable();
        rows.peek()?;
        let tiles = rows.enumerate().map(|(at, (id, icon, word, note))| {
            let this = cx.weak_entity();
            let entry = Entry::new(id, word.shared(lang))
                .icon(icon)
                .note(if pages::gathers(&self.at) { note } else { self.changed_words(id, lang).or(note) }.unwrap_or_default())
                .after(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(id.into(), window, cx));
                });
            div().flex_1().min_w(unit(200.0)).child(Stack::new(("inside", at)).fill(Fill::Card).child(entry))
        });
        Some(div().w_full().flex().flex_wrap().gap(theme.space(Size::M)).children(tiles).into_any_element())
    }

    pub(super) fn more(&self, page: &'static str, title: &SharedString, lang: Lang, cx: &Context<Self>) -> Button {
        let now = pages::has_ways(page).then(|| self.way_now(page, lang).map(|now| format!("{now} · {}", Word::GroupMore.text(lang)))).flatten();
        let words = now.or_else(|| self.changed_words(page, lang).filter(|_| !pages::has_ways(page))).unwrap_or_else(|| match page {
            pages::COLORS => Word::MoreAll.text(lang).replace("{}", &PRESETS.len().to_string()),
            _ => Word::GroupMore.text(lang).to_owned(),
        });
        let this = cx.weak_entity();
        Button::new(SharedString::from(format!("more-{page}")), format!("{words} ›"))
            .name(format!("{title} · {words}")).style(ButtonStyle::Ghost).size(Size::S)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(page.into(), window, cx));
            })
    }

    pub(super) fn deep_head(&self, title: SharedString, tip: SharedString, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let to = pages::tab_of(&self.at).to_owned();
        let above = pages::title(&to, &[], theme.lang, &self.panels.layout);
        let name = format!("{} · {above}", Word::StepBack.text(theme.lang));
        div().w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::S))
            .child(Button::new("back", above).name(name).icon("chevron-left").style(ButtonStyle::Ghost).size(Size::S).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(to.clone().into(), window, cx));
            }))
            .child(Text::plain("title", title).size(Size::S).bold(true))
            .child(div().flex_1().min_w_0().child(Text::plain("tip", tip).size(Size::S).paint(Tone::Dim).lines(1)))
            .into_any_element()
    }
}
