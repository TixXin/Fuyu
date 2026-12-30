use app_kernel::{Status, Why};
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
    toggle::Toggle,
    unit,
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div};

use super::{FreshSettings, abilities, body::headed, pages, plugin_trail, plugins::{self, views::{Category, say}}};
use crate::{Card, Good, Word, card_state::{did, state}, spec::said};

const WIDE: f32 = 400.0;
const ICON: f32 = 48.0;
const TRAIL_SHOWN: usize = 3;
const MEGABYTE: f64 = 1024.0 * 1024.0;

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

    fn summary(&self, lang: Lang) -> SharedString {
        match (self.card, self.good) {
            (Some(card), _) => said(&card.summary, lang),
            (None, Some(good)) => said(&good.summary, lang),
            (None, None) => SharedString::default(),
        }
    }

    fn icon(&self) -> IconSource {
        self.card.and_then(|card| card.icon.clone())
            .or_else(|| self.good.and_then(|good| good.icon.clone()))
            .unwrap_or_else(|| IconSource::Name("puzzle".into()))
    }

    fn author(&self, lang: Lang) -> SharedString {
        match (self.good, self.card) {
            (Some(good), _) if !good.official => good.publisher.clone().into(),
            (_, Some(card)) if !card.official => card.author(lang),
            _ => Word::ShopOfficial.shared(lang),
        }
    }

    fn installed(&self) -> bool {
        self.card.is_some() || self.good.is_some_and(|good| good.installed.is_some())
    }

    fn can_update(&self) -> bool {
        self.good.is_some_and(|good| good.can_update)
    }

    fn version(&self) -> String {
        let installed = self.card.map(|card| card.version.clone()).or_else(|| self.good.and_then(|good| good.installed.clone()));
        let offered = self.good.map(|good| good.version.clone());
        match (installed, offered, self.can_update()) {
            (Some(old), Some(new), true) if !old.is_empty() && !new.is_empty() && old != new => format!("{old} → {new}"),
            (Some(old), _, _) => old,
            (None, Some(new), _) => new,
            (None, None, _) => String::new(),
        }
    }

    fn id(&self) -> String {
        self.card.map(|card| card.plugin.clone()).or_else(|| self.good.map(|good| good.id.clone())).unwrap_or_default()
    }

    fn facts(&self, lang: Lang) -> Vec<(SharedString, SharedString)> {
        let runtime = self.card.map(|card| card.runtime).or_else(|| self.good.map(|good| good.runtime));
        let categories = self.good.map(|good| &good.categories).or_else(|| self.card.map(|card| &card.categories));
        let mut facts = vec![(say(lang, ("版本", "Version")), self.version().into())];
        if let Some(good) = self.good {
            facts.push((say(lang, ("大小", "Size")), format!("{:.1} MB", (good.size as f64 / MEGABYTE).max(0.1)).into()));
        }
        if let Some(runtime) = runtime {
            facts.push((say(lang, ("运行方式", "Runtime")), Word::runtime(runtime).shared(lang)));
        }
        if let Some(categories) = categories {
            facts.push((say(lang, ("分类", "Category")), Category::of(categories).name(lang)));
        }
        facts
    }
}

impl FreshSettings {
    pub(super) fn detail_drawer(&self, id: Option<&str>, open: bool, theme: &Theme, cx: &Context<Self>, close: fn(&mut Self)) -> AnyElement {
        let lang = theme.lang;
        let sheet = id.and_then(|id| self.detail(id, theme, cx));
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
        let lang = theme.lang;
        let shown = Shown {
            card: self.known.facts.card(id),
            good: self.known.facts.shop.as_ref().and_then(|shop| shop.goods.iter().find(|good| good.id == id)),
        };
        if shown.card.is_none() && shown.good.is_none() {
            return None;
        }
        let title = shown.title(lang);
        let head = self.detail_head(&shown, theme, cx);
        let main = self.detail_main(&shown, theme, cx);
        let mut actions = self.detail_actions(&shown, lang, cx).into_iter();
        let foot = actions.next().map(|first| {
            div().w_full().flex().items_center().gap(theme.space(Size::S))
                .child(div().flex_1().min_w_0().child(first))
                .children(actions.map(|action| div().flex_none().child(action)))
                .into_any_element()
        });
        let tail = Text::plain("id", shown.id()).size(Size::Xs).paint(Tone::Dim).selectable(true);
        let body = div().w_full().flex().flex_col().gap(theme.space(Size::L)).child(main).child(tail).into_any_element();
        Some(Sheet { title, head, body, foot })
    }

    fn detail_head(&self, shown: &Shown, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = shown.title(lang);
        let status = shown.card.map(|card| state(card)).filter(|(word, ..)| !matches!(word, Word::StateRunning | Word::StateIdle));
        let badges = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
            .child(Text::plain("author", shown.author(lang)).size(Size::S).paint(Tone::Dim))
            .children(shown.can_update().then(|| Badge::text(say(lang, ("可更新", "Update available"))).paint(Tone::Warn)))
            .children(status.map(|(word, tone, _)| Badge::text(word.shared(lang)).paint(tone)))
            .children((shown.card.is_none() && shown.installed()).then(|| Badge::text(Word::ShopInstalled.shared(lang)).paint(Tone::Good)));
        let toggle = shown.card.map(|card| {
            let (this, plugin) = (cx.weak_entity(), card.plugin.clone());
            let wanted = self.busy.get(&card.plugin).copied();
            Toggle::new("detail-on", format!("{} · {title}", Word::PluginEnabled.text(lang)), wanted.unwrap_or_else(|| plugins::enabled(card)))
                .bare()
                .disabled(!app_kernel::supports_runtime(card.runtime) || wanted.is_some())
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| this.turn(plugin.clone(), on, cx));
                })
        });
        div().w_full().flex().items_center().gap(theme.space(Size::M))
            .child(div().flex_none().size(unit(ICON)).flex().items_center().justify_center()
                .rounded(theme.radius(app_kit::Radius::Large)).bg(theme.colors.sunken)
                .child(Icon::new(shown.icon()).size(Size::Xl).paint(Tone::Accent)))
            .child(div().flex_1().min_w_0().flex().flex_col()
                .child(Text::plain("title", title.clone()).bold(true).size(Size::L))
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
        if has_settings {
            return true;
        }
        let owns = |offer: &crate::Offer| known.facts.owner(&offer.key) == id;
        known.facts.bar.iter().any(owns)
            || known.facts.pages.iter().any(owns)
            || known.facts.widgets.iter().any(owns)
            || known.tray_cards.iter().any(owns)
            || known.facts.commands.iter().any(|command| command.plugin == id)
    }

    fn detail_status(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let (word, tone, why) = state(card);
        let why = why.filter(|why| !why.is_empty());
        let retry = matches!(card.status, Status::Broken { .. } | Status::Off { why: Some(Why::Faults { .. }) });
        if why.is_none() && !retry && word != Word::NodeUnavailable {
            return None;
        }
        let mut message = word.text(lang).to_owned();
        if let Some(why) = why {
            message.push_str(" · ");
            message.push_str(why);
        }
        let disabled = !app_kernel::supports_runtime(card.runtime) || self.busy.contains_key(&card.plugin);
        let retry_button = retry.then(|| {
            let (this, plugin) = (cx.weak_entity(), card.plugin.clone());
            let title = said(&card.title, lang);
            Button::new("detail-retry", Word::PluginRetry.shared(lang))
                .name(format!("{} · {title}", Word::PluginRetry.text(lang)))
                .size(Size::S)
                .disabled(disabled)
                .on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.retry_plugin(plugin.clone(), cx));
                })
        });
        let row = div().w_full().flex().items_center().gap(theme.space(Size::S))
            .child(Text::plain("status-why", message).size(Size::S).paint(tone).grow(true).lines(4))
            .children(retry_button);
        Some(Stack::new("status-note").fill(Fill::Sunken).padded(Size::M).child(row).into_any_element())
    }

    fn detail_actions(&self, shown: &Shown, lang: Lang, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut actions = Vec::new();
        let put = shown.good.and_then(|good| self.put_button(good, lang, cx));
        let has_put = put.is_some();
        if let Some(put) = put {
            actions.push(put.style(ButtonStyle::Primary).wide(true).into_any_element());
        }
        let id = shown.id();
        if shown.installed() && self.has_plugin_page(&id) {
            let (this, page) = (cx.weak_entity(), pages::plugin_page(&id));
            let name = Word::PluginSettings.shared(lang);
            let button = Button::new("detail-settings", name).icon("settings").on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(page.clone().into(), window, cx));
            });
            actions.push(button.wide(!has_put).into_any_element());
        }
        if let Some(card) = shown.card {
            actions.push(self.away_button(card, true, lang, cx).wide(true).into_any_element());
        }
        actions
    }

    fn detail_main(&self, shown: &Shown, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let notices = shown.good.map(|good| {
            let mut notices = Self::good_notices(good, lang);
            if good.runtime == fuyu_api::PluginRuntime::Node
                && app_kernel::supports_runtime(good.runtime)
                && self.node_unsupported()
            {
                notices.insert(
                    0,
                    Text::plain("runtime", say(lang, ("此系统不支持 Node 插件", "Node plugins are unavailable on this system")))
                        .size(Size::S)
                        .paint(Tone::Warn)
                        .lines(3)
                        .into_any_element(),
                );
            }
            notices
        }).unwrap_or_default();
        let notes = shown.good.map(|good| (good, said(&good.notes, lang))).filter(|(_, notes)| !notes.is_empty()).map(|(good, notes)| {
            let title = if good.can_update { format!("{} · {}", good.version, Word::ShopNotes.text(lang)).into() } else { Word::ShopNotes.shared(lang) };
            headed(title, Stack::new("notes").fill(Fill::Sunken).padded(Size::L).child(Text::plain("notes", notes).size(Size::S)), theme)
        });
        let offered = shown.good.filter(|good| shown.card.is_none() || good.can_update);
        let abilities = match (offered, shown.card) {
            (Some(good), _) => abilities::listed(good.needs.iter().map(String::as_str), good.runtime, lang),
            (None, Some(card)) => abilities::listed(card.services.iter().map(|service| service.name.as_str()), card.runtime, lang),
            (None, None) => None,
        };
        let betas = shown.good.and_then(|good| self.beta_toggle(good, lang, cx));
        let forget = shown.card.map(|card| div().w_full().flex().child(self.away_button(card, false, lang, cx)));
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .children(notices)
            .children(shown.good.and_then(|good| self.good_picture(good, lang)))
            .children(shown.card.and_then(|card| self.detail_status(card, theme, cx)))
            .children(shown.card.and_then(|card| Self::plugin_off(card, theme)))
            .child(Text::plain("summary", shown.summary(lang)).size(Size::S))
            .child(Facts::new(shown.facts(lang)))
            .children(notes)
            .children(abilities.map(|lines| headed(Word::Abilities.shared(lang), lines, theme)))
            .children(shown.card.and_then(|card| self.plugin_services(card, theme, cx)))
            .children(shown.card.and_then(|card| self.detail_trail(card, theme, cx)))
            .children(betas.map(super::body::flush))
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
            picture: None,
            categories: Vec::new(),
            publisher: "ann".into(),
            official: false,
            version: "2.0.0".into(),
            size: 100,
            needs: Vec::new(),
            installed: Some("1.0.0".into()),
            can_update: true,
            moved: None,
            beta: false,
            has_beta: false,
            going: None,
            hitch: None,
        };
        let updating = Shown { card: Some(&installed), good: Some(&good) };
        assert_eq!(updating.version(), "1.0.0 → 2.0.0");
        let current = Shown { card: Some(&installed), good: Some(&Good { can_update: false, ..good }) };
        assert_eq!(current.version(), "1.0.0");
    }
}
