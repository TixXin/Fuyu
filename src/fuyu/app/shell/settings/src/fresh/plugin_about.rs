use std::path::Path;

use app_kernel::{Did, ServicePhase, Status, Trace};
use app_kit::{
    Lang, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    icon::Icon,
    stack::{Fill, Stack},
    text::Text,
    time_text::{Clock, TimeText},
    toast::Toast,
    unit,
};
use gpui::{AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{FreshSettings, body::headed, pages};
use crate::{Act, Card, Word, spec::said, card_state::did};

const FIRST: usize = 5;

fn short(what: &str, home: Option<&Path>) -> String {
    let plain = |path: &str| path.replace('\\', "/");
    let home = home.map(|home| plain(&home.to_string_lossy())).filter(|home| home.len() > 1);
    match home.and_then(|home| plain(what).strip_prefix(&home).map(str::to_owned)) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => what.to_owned(),
    }
}

fn told(trace: &Trace, home: Option<&Path>, lang: Lang) -> SharedString {
    match (trace.did, trace.what.as_ref()) {
        (Did::Clipboard, "borrowed it") => Word::ClipBorrowed.shared(lang),
        (Did::Clipboard, "read content marked not to be recorded") => Word::ClipPrivate.shared(lang),
        (_, what) => short(what, home).into(),
    }
}

fn row(at: usize, trace: &Trace, home: Option<&Path>, theme: &Theme) -> AnyElement {
    let lang = theme.lang;
    let text = |id: &'static str, words: SharedString| Text::plain((id, at), words).size(Size::S);
    div().w_full().flex().items_baseline().gap(theme.space(Size::M))
        .child(div().flex_none().w(unit(132.0)).child(text("did", did(trace.did).shared(lang)).paint(Tone::Dim).lines(1)))
        .child(div().flex_1().min_w_0().child(text("what", told(trace, home, lang)).lines(2).selectable(true)))
        .child(div().flex_none().flex().gap(theme.space(Size::S))
            .child(text("times", format!("{} {}", trace.times, Word::Times.text(lang)).into()).paint(Tone::Dim))
            .child(TimeText::new(("last", at), Clock::Ago(trace.last)).size(Size::S).paint(Tone::Dim)))
        .into_any_element()
}

impl FreshSettings {
    fn uninstall(&mut self, plugin: String, keep_data: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.contains_key(&plugin) {
            return;
        }
        let lang = Theme::of(cx).lang;
        let title = self.known.facts.card(&plugin).map_or_else(|| plugin.clone().into(), |card| said(&card.title, lang));
        self.busy.insert(plugin.clone(), true);
        self.problem = None;
        cx.notify();
        let (source, id) = (std::sync::Arc::clone(&self.source), plugin.clone());
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_spawn(async move { source.act(&id, Act::Uninstall { keep_data }).await }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy.remove(&plugin);
                match done {
                    Ok(()) => {
                        if pages::plugin_of(&this.at) == Some(plugin.as_str()) && let Some(above) = this.parent() {
                            this.enter(above.into(), window, cx);
                        }
                        let handle = window.window_handle();
                        let words = Word::Uninstalled.text(lang).replace("{}", &title);
                        cx.defer(move |cx| {
                            Toast::new("uninstalled", words).show_over(handle, cx);
                        });
                    }
                    Err(why) => this.say_problem_of(&title, Word::NotDone, &why, cx),
                }
                this.reload(cx);
            });
        }).detach();
    }

    fn plugin_update(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let good = self.known.facts.shop.as_ref()?.goods.iter().find(|good| good.id == card.plugin && good.can_update)?;
        let notes = said(&good.notes, lang);
        let words = div().flex_1().min_w_0().flex().flex_col().gap(theme.space(Size::Xs))
            .child(div().flex().flex_wrap().items_center().gap(theme.space(Size::S))
                .child(Text::plain("new", Word::PluginNew.text(lang).replace("{}", &good.version)).bold(true))
                .child(Badge::text(Word::runtime(good.runtime).shared(lang)).paint(Tone::Dim)))
            .children((!notes.is_empty()).then(|| Text::plain("notes", notes).size(Size::S).paint(Tone::Dim).lines(4)));
        let line = div().w_full().flex().items_center().gap(theme.space(Size::L))
            .child(Icon::new("arrow-up-from-line").size(Size::L).paint(Tone::Accent)).child(words).children(self.put_button(good, lang, cx));
        Some(Stack::new("update").fill(Fill::Card).padded(Size::L).child(line).into_any_element())
    }

    fn plugin_services(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let mut told = Vec::new();
        let rows: Vec<_> = card.services.iter().filter(|service| service.phase != ServicePhase::Ready).enumerate().filter_map(|(at, service)| {
            let partner = service.provider.as_deref().and_then(|id| self.known.facts.card(id));
            let name = partner.map_or_else(|| service.name.clone(), |card| said(&card.title, lang).to_string());
            if told.contains(&name) {
                return None;
            }
            told.push(name.clone());
            let (word, tone) = match service.phase {
                ServicePhase::Ready | ServicePhase::Starting => (Word::StateStarting, Tone::Info),
                ServicePhase::Missing => (Word::PartnerNone, Tone::Dim),
                ServicePhase::Off => (Word::PartnerOff, Tone::Dim),
                ServicePhase::Failed => (Word::ServiceFailed, Tone::Danger),
            };
            let about = partner.map(|card| said(&card.summary, lang)).filter(|about| service.phase == ServicePhase::Off && !about.is_empty());
            let start = partner.filter(|_| service.phase == ServicePhase::Off).map(|partner| {
                let (this, plugin) = (cx.weak_entity(), partner.plugin.clone());
                Button::new("start", Word::PartnerTurnOn.shared(lang)).name(format!("{} · {name}", Word::PartnerTurnOn.text(lang))).size(Size::S)
                    .disabled(self.busy.contains_key(&partner.plugin))
                    .on_press(move |_, cx| {
                        let _ = this.update(cx, |this, cx| this.turn(plugin.clone(), true, cx));
                    })
            });
            let open = partner.map(|partner| {
                let (this, page) = (cx.weak_entity(), pages::plugin_page(&partner.plugin));
                Button::new("open", Word::ServiceOpen.shared(lang)).name(format!("{} · {name}", Word::ServiceOpen.text(lang))).style(ButtonStyle::Ghost).size(Size::S).on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(page.clone().into(), window, cx));
                })
            });
            Some(div().id(("service", at)).w_full().flex().items_center().gap(theme.space(Size::L))
                .child(div().flex_1().min_w_0().flex().flex_col()
                    .child(Text::plain("name", name))
                    .child(Text::plain("state", about.unwrap_or_else(|| word.shared(lang))).size(Size::S).paint(tone).lines(2)))
                .child(div().flex_none().flex().items_center().gap(theme.space(Size::Xs)).children(open).children(start)))
        }).collect();
        (!rows.is_empty()).then(|| headed(Word::PluginNeeds.shared(lang), Stack::new("services").fill(Fill::Card).padded(Size::L).gap(Size::M).children(rows), theme))
    }

    fn plugin_traces(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let mut traces: Vec<_> = card.traces.iter().collect();
        traces.sort_by_key(|trace| std::cmp::Reverse(trace.last));
        let is_open = self.traced.as_deref() == Some(card.plugin.as_str());
        let shown = if is_open { traces.len() } else { FIRST.min(traces.len()) };
        let more = (traces.len() > FIRST).then(|| {
            let (this, plugin) = (cx.weak_entity(), card.plugin.clone());
            let label = if is_open { Word::ShowFewer.shared(lang) } else { Word::ShowAll.text(lang).replace("{}", &traces.len().to_string()).into() };
            Button::new("more", label).style(ButtonStyle::Ghost).size(Size::S).expanded(is_open).on_press(move |_, cx| {
                let plugin = plugin.clone();
                let _ = this.update(cx, |this, cx| {
                    this.traced = (!is_open).then_some(plugin);
                    cx.notify();
                });
            })
        });
        let home = std::env::home_dir();
        let nothing = traces.is_empty().then(|| Text::plain("nothing", Word::TrailNothing.shared(lang)).size(Size::S).paint(Tone::Dim));
        let since = traces.iter().map(|trace| trace.first).min().map(|first| {
            div().flex().items_baseline().gap(theme.space(Size::Xs))
                .child(Text::plain("since", Word::TrailSince.shared(lang)).size(Size::S).paint(Tone::Dim))
                .child(TimeText::new("since-time", Clock::Ago(first)).size(Size::S).paint(Tone::Dim))
        });
        let trail = Stack::new("trail").fill(Fill::Card).padded(Size::L).gap(Size::S)
            .children(nothing)
            .children(since)
            .children(traces[..shown].iter().enumerate().map(|(at, trace)| row(at, trace, home.as_deref(), theme)))
            .children(more.map(|more| div().child(more)));
        headed(Word::Trail.shared(lang), trail, theme)
    }

    fn plugin_away(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let button = |id: &'static str, word: Word, ask: Word, keep_data: bool| {
            let (this, plugin) = (cx.weak_entity(), card.plugin.clone());
            Button::new(id, word.shared(lang)).tone(Tone::Danger).style(ButtonStyle::Ghost).confirm(ask.shared(lang))
                .disabled(self.busy.contains_key(&card.plugin))
                .on_press(move |window, cx| {
                    let plugin = plugin.clone();
                    let _ = this.update(cx, |this, cx| this.uninstall(plugin, keep_data, window, cx));
                })
        };
        div().w_full().flex().flex_wrap().gap(theme.space(Size::S))
            .child(button("uninstall", Word::Uninstall, Word::UninstallAsk, true))
            .child(button("uninstall-all", Word::UninstallAll, Word::UninstallAllAsk, false))
            .into_any_element()
    }

    pub(super) fn plugin_about(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .children(self.plugin_services(card, theme, cx))
            .child(self.plugin_traces(card, theme, cx))
            .child(self.plugin_away(card, theme, cx))
            .into_any_element()
    }

    pub(super) fn plugin_off(card: &Card, theme: &Theme) -> Option<AnyElement> {
        if matches!(card.status, Status::Off { why: Some(app_kernel::Why::Faults { .. }) }) || !matches!(card.status, Status::Off { .. }) || !app_kernel::supports_runtime(card.runtime) {
            return None;
        }
        Some(div().w_full()
            .child(Text::plain("off", Word::PluginOffNote.shared(theme.lang)).size(Size::S).paint(Tone::Dim))
            .into_any_element())
    }

    pub(super) fn plugin_news(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        self.plugin_update(card, theme, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_in_the_home_folder_is_shown_without_it() {
        let shown = |what: &str| short(what, Some(Path::new("/Users/me")));
        assert_eq!(shown("/Users/me/Library/Notes"), "~/Library/Notes");
        assert_eq!(shown("/Users/me"), "~");
        assert_eq!(shown("/Users/meg/Notes"), "/Users/meg/Notes");
        assert_eq!(shown("api.github.com"), "api.github.com");
        assert_eq!(short("/Users/me/x", None), "/Users/me/x");
        assert_eq!(short("C:/Users/me/Notes", Some(Path::new("C:\\Users\\me"))), "~/Notes");
    }
}
