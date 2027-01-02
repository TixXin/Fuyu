mod target;

#[cfg(test)]
use app_kernel::Status;
use app_kit::{
    Lang, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    drawer::Drawer,
    facts::Facts,
    icon::{Icon, IconSource},
    stack::{Fill, Stack},
    text::Text,
    time_text::{Clock, TimeText},
    unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div,
};

use super::{FreshSettings, abilities, body::headed, market::{native_note, web_note}, pages, plugin_trail, plugins::{switch::Switch, views::{Category, say}}};
use crate::{Card, Good, Moved, Word, card_state::{did, state}, spec::said};

pub(super) use target::Target;

const WIDE: f32 = 400.0;
const ICON: f32 = 48.0;
const TRAIL_SHOWN: usize = 3;

pub(super) struct Sheet {
    pub(super) title: SharedString,
    pub(super) head: AnyElement,
    pub(super) body: AnyElement,
    pub(super) foot: Option<AnyElement>,
}

struct Shown<'a> {
    card: Option<&'a Card>,
    good: Option<&'a Good>,
}

impl Shown<'_> {
    fn title(&self, lang: Lang) -> SharedString {
        match (self.card, self.good) {
            (Some(card), _) => said(&card.title, lang),
            (None, Some(good)) => said(&good.title, lang),
            (None, None) => Word::PluginDetails.shared(lang),
        }
    }

    fn can_update(&self) -> bool {
        self.good.is_some_and(|good| good.can_update)
    }

    fn version(&self) -> String {
        let installed = self.card.map(|card| card.version.clone());
        let offered = self.good.map(|good| good.version.clone());
        match (installed, offered, self.can_update()) {
            (Some(old), Some(new), true) if !old.is_empty() && !new.is_empty() && old != new => format!("{old} → {new}"),
            (Some(old), _, _) => old,
            (None, Some(new), _) => new,
            (None, None, _) => String::new(),
        }
    }
}

fn installed(card: &Card, lang: Lang) -> String {
    let publisher = if card.official { Word::ShopOfficial } else { Word::DetailUnknown };
    format!("{} {} · {} · {}", Word::DetailCurrent.text(lang), card.version,
        Word::runtime(card.runtime).text(lang), publisher.text(lang))
}

fn publisher(good: &Good, lang: Lang) -> String {
    let name = good.publisher.trim();
    match (good.official, name.is_empty()) {
        (true, true) => Word::ShopOfficial.text(lang).to_owned(),
        (true, false) => format!("{} · {name}", Word::ShopOfficial.text(lang)),
        (false, true) => Word::DetailUnknown.text(lang).to_owned(),
        (false, false) => Word::DetailPublisher.text(lang).replace("{}", name),
    }
}

fn listing(good: &Good, lang: Lang, verified: bool) -> String {
    let label = if verified && good.can_update { Word::DetailUpdate } else { Word::DetailListing };
    let mut line = format!("{} {} · {} · {}", label.text(lang), good.version, Word::runtime(good.runtime).text(lang), publisher(good, lang));
    if let Some(moved) = good.moved {
        let word = match moved {
            Moved::Signer => Word::MarketSigner,
            Moved::Repository => Word::MarketRepo,
        };
        line.push_str(&format!(" · {}", word.text(lang)));
    }
    line
}

impl Target<'_> {
    fn fallback_listing(&self) -> Option<&Good> {
        self.shown.good.filter(|_| self.shown.card.is_none() || self.issue.is_none())
    }

    fn icon(&self) -> IconSource {
        self.shown.card.and_then(|card| card.icon.clone())
            .or_else(|| self.fallback_listing().and_then(|good| good.icon.clone()))
            .unwrap_or_else(|| IconSource::Name("puzzle".into()))
    }

    fn part_of(&self) -> Option<&str> {
        self.shown.card.and_then(|card| card.part_of.as_deref())
            .or_else(|| self.fallback_listing().and_then(|good| good.part_of.as_deref()))
    }

    fn name(&self, lang: Lang) -> SharedString {
        let mut parts = vec![self.shown.title(lang).to_string(), self.id.to_owned()];
        if let Some(card) = self.shown.card {
            parts.push(installed(card, lang));
        }
        if let Some(good) = self.shown.good {
            let title = said(&good.title, lang);
            if title != self.shown.title(lang) {
                parts.push(title.to_string());
            }
            parts.push(listing(good, lang, self.issue.is_none()));
        }
        if let Some(issue) = self.issue {
            parts.push(issue.text(lang).to_owned());
        }
        parts.join(" · ").into()
    }

    pub(super) fn comparison(&self, theme: &Theme, footer: bool) -> AnyElement {
        let lang = theme.lang;
        let rows = div().w_full().flex().flex_col().gap(theme.space(Size::Xs))
            .children(self.shown.card.map(|card| Text::plain("original", installed(card, lang)).size(Size::Xs).paint(Tone::Dim)))
            .children(self.shown.good.map(|good| {
                let title = said(&good.title, lang);
                let line = listing(good, lang, self.issue.is_none());
                let proposed = if title == self.shown.title(lang) { line } else { format!("{title} · {line}") };
                Text::plain("proposed", proposed).size(Size::S).bold(true)
            }));
        let summary = if footer {
            div().id("review").max_h(unit(108.0)).overflow_y_scroll().child(rows).into_any_element()
        } else {
            rows.into_any_element()
        };
        div().w_full().flex().flex_col().gap(theme.space(Size::Xs))
            .child(summary)
            .children(self.issue.map(|issue| Text::plain("reason", issue.shared(lang)).size(Size::S).paint(Tone::Warn)))
            .into_any_element()
    }
}

impl FreshSettings {
    pub(super) fn detail_drawer(&self, id: Option<&str>, open: bool, theme: &Theme, cx: &Context<Self>, close: fn(&mut Self)) -> AnyElement {
        let lang = theme.lang;
        let sheet = id.and_then(|id| self.detail_sheet(id, open, theme, cx));
        let title = sheet.as_ref().map_or_else(|| Word::PluginDetails.shared(lang), |sheet| sheet.title.clone());
        let this = cx.weak_entity();
        let mut drawer = Drawer::new("plugin-detail", title, Word::Close.shared(lang), open && sheet.is_some())
            .width(WIDE)
            .on_close(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    close(this);
                    cx.notify();
                });
            });
        if let Some(sheet) = sheet {
            drawer = drawer.head(sheet.head).child(sheet.body);
            if let Some(foot) = sheet.foot {
                drawer = drawer.foot(foot);
            }
        }
        div().absolute().child(drawer).into_any_element()
    }

    pub(super) fn detail(&self, id: &str, theme: &Theme, cx: &Context<Self>) -> Option<Sheet> {
        self.detail_sheet(id, true, theme, cx)
    }

    fn detail_sheet(&self, id: &str, active: bool, theme: &Theme, cx: &Context<Self>) -> Option<Sheet> {
        let target = Target::read(self, id);
        let shown = &target.shown;
        if self.at != crate::pages::MARKET && shown.card.is_none() {
            return None;
        }
        let title = target.name(theme.lang);
        let head = self.detail_head(&target, theme, cx);
        let body = self.detail_main(&target, theme, cx);
        let foot = active.then(|| self.detail_actions(&target, theme, cx)).flatten();
        let wrap = |slot, child| if active {
            target.bind(slot, child, cx)
        } else {
            div().id(slot).capture_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .capture_key_down(|_, _, cx| cx.stop_propagation()).child(child).into_any_element()
        };
        let head = wrap("detail-head", head);
        let body = wrap("detail-body", body);
        Some(Sheet { title, head, body, foot })
    }

    fn detail_head(&self, target: &Target, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let shown = &target.shown;
        let switch = shown.card.map(|card| Switch::new(self, card, lang));
        let paused = switch.as_ref().is_some_and(|switch| switch.status == Word::StatePaused);
        let status = shown.card.map(|card| {
            let (word, tone, _) = state(card);
            if paused { (Word::StatePaused, Tone::Warn) } else { (word, tone) }
        }).filter(|(word, _)| !matches!(word, Word::StateRunning | Word::StateIdle));
        let author = shown.card.map(|card| card.author(lang))
            .or_else(|| shown.good.map(|good| publisher(good, lang).into()));
        let badges = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
            .child(Text::plain("detail-id", target.id.to_owned()).size(Size::S).paint(Tone::Dim).lines(2).expands(false))
            .children(author.map(|author| Text::plain("author", author).size(Size::S).paint(Tone::Dim).lines(2).expands(false)))
            .children((target.issue.is_none() && shown.can_update()).then(|| Badge::text(say(lang, ("可更新", "Update available"))).paint(Tone::Warn)))
            .children(status.map(|(word, tone)| Badge::text(word.shared(lang)).paint(tone)))
            .children((shown.card.is_none() && shown.good.is_some_and(|good| good.installed.is_some())).then(|| {
                Badge::text(say(lang, ("市场记录为已安装", "Listed as installed"))).paint(Tone::Warn)
            }));
        let toggle = switch.map(|switch| {
            div().id("detail-switch").child(switch.toggle(&cx.weak_entity()))
        });
        div().w_full().flex().items_center().gap(theme.space(Size::M))
            .child(div().flex_none().size(unit(ICON)).flex().items_center().justify_center()
                .rounded(theme.radius(app_kit::Radius::Large)).bg(theme.colors.sunken)
                .child(Icon::new(target.icon()).size(Size::Xl).paint(Tone::Accent)))
            .child(div().flex_1().min_w_0().flex().flex_col()
                .child(Text::plain("title", shown.title(lang)).bold(true).size(Size::L).lines(2).expands(false))
                .child(badges))
            .children(toggle.map(|toggle| div().flex_none().child(toggle)))
            .into_any_element()
    }

    pub(super) fn has_plugin_page(&self, id: &str) -> bool {
        let known = &self.known;
        let has_settings = known.facts.card(id).is_some_and(|card| card.settings)
            || known.facts.entries.iter().any(|entry| {
                entry.plugin == id && (!entry.settings.is_empty() || entry.values.failed || !entry.values.blocks.is_empty())
            });
        if has_settings || known.facts.parts_of(id).next().is_some() {
            return true;
        }
        let owns = |offer: &crate::Offer| known.facts.owner(&offer.key) == id;
        known.facts.bar.iter().any(owns)
            || known.facts.pages.iter().any(owns)
            || known.facts.widgets.iter().any(owns)
            || known.tray_cards.iter().any(owns)
            || known.facts.commands.iter().any(|command| command.plugin == id)
    }

    fn detail_status(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let switch = Switch::new(self, card, theme.lang);
        let why = state(card).2.filter(|why| !why.is_empty());
        let row = div().w_full().flex().items_center().gap(theme.space(Size::S))
            .child(Text::plain("status", switch.description.clone()).size(Size::S).paint(switch.tone).grow(true).lines(4))
            .children(switch.retry(&cx.weak_entity()).map(|button| div().id("detail-retry").child(button)));
        Stack::new("status-note").fill(Fill::Sunken).padded(Size::M).gap(Size::S)
            .child(row)
            .children(why.map(|why| Text::plain("status-why", why.to_owned()).size(Size::S).paint(switch.tone).lines(4)))
            .children(self.switch_feedback(Some(card), theme.lang, cx))
            .into_any_element()
    }

    fn detail_actions(&self, target: &Target, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let shown = &target.shown;
        let put = target.actionable().and_then(|good| self.put_button(good, lang, cx));
        let has_put = put.is_some();
        let split = target.split();
        let settings = shown.card.filter(|_| self.has_plugin_page(target.id)).map(|card| {
            let (this, page) = (cx.weak_entity(), pages::plugin_page(&card.plugin));
            let name = format!("{} · {} · {}", Word::PluginSettings.text(lang), said(&card.title, lang), card.plugin);
            let button = if split || !has_put {
                Button::new("detail-settings", Word::PluginSettings.shared(lang)).icon("settings").name(name)
            } else {
                Button::icon_only("detail-settings", "settings", name)
            };
            button.on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(page.clone().into(), window, cx));
            })
        });
        let away = shown.card.map(|card| self.away_button(card, true, lang, cx));
        let review = target.issue.is_some() || has_put;
        if !review && away.is_none() {
            return None;
        }
        let only_away = !has_put && settings.is_none();
        let actions = div().w_full().flex().items_center().gap(theme.space(Size::S))
            .children(put.map(|put| div().flex_1().min_w_0().child(put.style(ButtonStyle::Primary).wide(true))))
            .children(settings)
            .children(away.map(|away| away.wide(only_away)));
        let foot = div().id("detail-actions").role(Role::Group).aria_label(target.name(lang))
            .w_full().flex().flex_col().gap(theme.space(Size::S))
            .children(review.then(|| target.comparison(theme, !split)))
            .child(actions);
        Some(target.bind("detail-footer", foot, cx))
    }

    fn detail_main(&self, target: &Target, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let shown = &target.shown;
        let show_status = self.at == crate::pages::MARKET || !self.shelf.is_peeking();
        let full = shown.title(lang);
        let current = shown.card.map(|card| {
            let uses = abilities::listed(card.services.iter().map(|service| service.name.as_str()), card.runtime, lang);
            let summary = said(&card.summary, lang);
            div().id("installed").w_full().flex().flex_col().gap(theme.space(Size::M))
                .children(show_status.then(|| self.detail_status(card, theme, cx)))
                .child(Text::plain("source", installed(card, lang)).bold(true).size(Size::S))
                .children((!card.categories.is_empty()).then(|| {
                    let category = Category::of(&card.categories).name(lang);
                    Text::plain("category", format!("{} · {category}", say(lang, ("分类", "Category")))).size(Size::S).paint(Tone::Dim)
                }))
                .children((!summary.is_empty()).then(|| Text::plain("summary", summary).size(Size::S)))
                .children(uses.map(|lines| headed(Word::Abilities.shared(lang), lines, theme)))
                .children(Self::plugin_off(card, theme))
                .children((card.web_window && card.web_page.is_none() && shown.good.is_none_or(|good| good.web_window.is_none()))
                    .then(|| web_note(None, lang)))
                .children((card.has_native_page && card.native_page.is_none() && shown.good.is_none_or(|good| good.native_page.is_none()))
                    .then(|| native_note(None, lang)))
                .children(self.plugin_look(card, theme, cx))
        });
        let market = shown.good.map(|good| {
            let offer = shown.card.is_none() || good.can_update;
            let show_notes = offer || shown.card.is_some_and(|card| card.version == good.version);
            let uses = offer.then(|| abilities::listed(good.needs.iter().map(String::as_str), good.runtime, lang)).flatten();
            let ability = if shown.card.is_some() { Word::DetailUses } else { Word::Abilities };
            let notes = if show_notes { crate::spec::said_or_fallback(&good.notes, lang) } else { Default::default() };
            let heading = format!("{} · {}", Word::ShopNotes.text(lang), good.version);
            let summary = said(&good.summary, lang);
            let title = said(&good.title, lang);
            let mut notices = Self::good_notices(good, lang);
            if good.runtime == fuyu_api::PluginRuntime::Node
                && app_kernel::supports_runtime(good.runtime)
                && self.node_unsupported()
            {
                notices.insert(0, Text::plain("runtime", say(lang, ("此系统不支持 Node 插件", "Node plugins are unavailable on this system")))
                    .size(Size::S).paint(Tone::Warn).lines(3).into_any_element());
            }
            let facts = vec![
                (say(lang, ("版本", "Version")), if good.can_update && target.issue.is_none() { shown.version() } else { good.version.clone() }.into()),
                (say(lang, ("大小", "Size")), super::market::whole_size(good, lang)),
                (say(lang, ("分类", "Category")), Category::of(&good.categories).name(lang)),
            ];
            let beta = target.actionable().and_then(|good| self.beta_toggle(good, lang, cx));
            div().id("listing").w_full().flex().flex_col().gap(theme.space(Size::M))
                .children((title != shown.title(lang)).then(|| Text::plain("new-title", title).bold(true)))
                .child(Text::plain("source", listing(good, lang, target.issue.is_none())).bold(true).size(Size::S))
                .children(notices)
                .children((offer && !summary.is_empty()).then(|| Text::plain("summary", summary).size(Size::S)))
                .child(Facts::new(facts))
                .children(self.comes_along(good, theme, cx))
                .children(self.goes_well_with(good, theme, cx))
                .children(uses.map(|lines| headed(ability.shared(lang), lines, theme)))
                .children((!notes.is_empty()).then(|| {
                    headed(heading.into(), Stack::new("notes").fill(Fill::Sunken).padded(Size::L)
                        .child(Text::plain("release-notes", notes).size(Size::S)), theme)
                }))
                .children(beta.map(super::body::flush))
        });
        let forget = shown.card.map(|card| div().w_full().flex().child(self.away_button(card, false, lang, cx)));
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .children((full.chars().count() > 20).then(|| Text::plain("full-title", full).bold(true).size(Size::S)))
            .children(self.head_link(target.id, target.part_of(), theme, cx))
            .children(current)
            .children(market)
            .children((shown.card.is_some() || shown.good.is_some()).then(|| self.family(target.id, theme, cx)).flatten())
            .children(shown.card.and_then(|card| self.plugin_services(card, theme, cx)))
            .children(shown.card.and_then(|card| self.detail_trail(card, theme, cx)))
            .child(Text::plain("plugin-id", target.id.to_owned()).size(Size::Xs).paint(Tone::Dim).selectable(true))
            .children(forget)
            .into_any_element()
    }

    fn detail_trail(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let mut latest: Vec<_> = card.traces.iter().collect();
        if latest.is_empty() {
            let nothing = Text::plain("nothing", Word::TrailNothing.shared(lang)).size(Size::S).paint(Tone::Dim);
            return Some(headed(Word::Trail.shared(lang), Stack::new("latest").fill(Fill::Sunken).padded(Size::L).child(nothing), theme));
        }
        latest.sort_by_key(|trace| std::cmp::Reverse(trace.last));
        let home = std::env::home_dir();
        let rows = latest.into_iter().take(TRAIL_SHOWN).enumerate().map(|(at, trace)| {
            div().id(("trace", at)).w_full().flex().flex_col()
                .child(Text::plain("what", plugin_trail::told(trace, home.as_deref(), lang)).size(Size::S).lines(2))
                .child(div().flex().items_baseline().gap(theme.space(Size::Xs))
                    .child(Text::plain("did", format!("{} · {}", did(trace.did).text(lang), trace.times)).size(Size::Xs).paint(Tone::Dim))
                    .child(TimeText::new(("when", at), Clock::Ago(trace.last)).size(Size::Xs).paint(Tone::Dim)))
        });
        let (this, page) = (cx.weak_entity(), pages::plugin_page(&card.plugin));
        let all = Button::new("all-traces", say(lang, ("全部记录", "All activity"))).style(ButtonStyle::Ghost).size(Size::S).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.enter(page.clone().into(), window, cx));
        });
        let list = Stack::new("latest").fill(Fill::Sunken).padded(Size::L).gap(Size::M)
            .children(rows.map(IntoElement::into_any_element))
            .child(div().flex().child(all));
        Some(headed(Word::Trail.shared(lang), list, theme))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{shop::Good, tests::source::card};

    #[test]
    fn version_shows_old_and_new_when_update_is_available() {
        let installed = card("demo", Status::Running);
        let good = Good {
            runtime: fuyu_api::PluginRuntime::Rust,
            id: "demo".into(),
            title: fuyu_api::Words::default(),
            summary: fuyu_api::Words::default(),
            notes: fuyu_api::Words::default(),
            icon: None,
            categories: Vec::new(),
            publisher: "ann".into(),
            official: false,
            version: "2.0.0".into(),
            size: 100,
            needs: Vec::new(),
            part_of: None,
            company: Default::default(),
            bundle: None,
            web_window: None,
            native_page: None,
            installed: Some("1.0.0".into()),
            can_update: true,
            moved: None,
            beta: false,
            has_beta: false,
            pictures: Vec::new(),
            going: None,
            hitch: None,
        };
        let updating = Shown { card: Some(&installed), good: Some(&good) };
        assert_eq!(updating.version(), "1.0.0 → 2.0.0");
        let current = Shown { card: Some(&installed), good: Some(&Good { can_update: false, ..good }) };
        assert_eq!(current.version(), "1.0.0");
    }
}
