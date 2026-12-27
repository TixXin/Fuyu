use app_kernel::{Did, Status, Trace, Why};
use app_kit::{
    Draw, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::{Icon, IconSource},
    input::{EditorFocus, draw, editor_focus},
    stack::{Fill, Stack},
    text::Text,
    time_text::{Clock, TimeText},
    toggle::Toggle,
    unit,
};
use fuyu_api::PluginRuntime;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder,
};

use super::SettingsWindow;
use crate::{Act, Card, Word, pages::{LAYOUT, MARKET}, spec::said};

pub(crate) fn state(card: &Card) -> (Word, Tone, Option<&str>) {
    match &card.status {
        Status::Off { why } => match why {
            None | Some(Why::User) => (Word::StateOff, Tone::Dim, None),
            Some(Why::Paused) => (Word::StatePaused, Tone::Warn, None),
            Some(Why::Faults { detail }) => (Word::StateFaults, Tone::Danger, Some(detail)),
            Some(Why::Revoked { detail }) => (Word::StateRevoked, Tone::Danger, Some(detail)),
        },
        Status::NotNeeded => (Word::StateNotNeeded, Tone::Dim, None),
        Status::Running | Status::Idle if card.slowed => (Word::StateSlowed, Tone::Warn, None),
        Status::Idle => (Word::StateIdle, Tone::Good, None),
        Status::Starting => (Word::StateStarting, Tone::Info, None),
        Status::Running => (Word::StateRunning, Tone::Good, None),
        Status::Waiting { why } => (Word::StateWaiting, Tone::Warn, Some(why)),
        Status::Updating => (Word::StateUpdating, Tone::Info, None),
        Status::Broken { why } if why == Status::NODE_UNAVAILABLE => {
            (Word::NodeUnavailable, Tone::Warn, None)
        }
        Status::Broken { why } => (Word::StateBroken, Tone::Danger, Some(why)),
    }
}

pub(crate) fn did(did: Did) -> Word {
    match did {
        Did::OtherSecret => Word::DidOtherSecret,
        Did::Lent => Word::DidLent,
        Did::Notifications => Word::DidNotifications,
        Did::Clipboard => Word::DidClipboard,
        Did::Program => Word::DidProgram,
        Did::OutsideRead => Word::DidOutsideRead,
        Did::OutsideWrite => Word::DidOutsideWrite,
        Did::OutsideDelete => Word::DidOutsideDelete,
        Did::Domain => Word::DidDomain,
        Did::Approval => Word::DidApproval,
    }
}

impl SettingsWindow {
    pub(super) fn runtime_badge(&self, runtime: PluginRuntime) -> AnyElement {
        let label = Word::runtime(runtime).shared(self.lang);
        div()
            .id("runtime")
            .role(Role::Label)
            .aria_label(label.clone())
            .child(Badge::text(label))
            .into_any_element()
    }

    pub(super) fn plugins(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if self.chosen.is_none() || self.named.is_empty() || !self.loaded {
            return if self.loaded {
                Empty::new(
                    "none",
                    EmptyKind::Nothing,
                    Word::PluginsNothing.shared(self.lang),
                )
                .action(self.link(MARKET, Word::BrowseMarket.shared(self.lang), cx))
                .into_any_element()
            } else {
                Empty::new("loading", EmptyKind::Loading, "")
                    .rows(3)
                    .into_any_element()
            };
        }
        let card = self.chosen.as_deref().and_then(|id| self.facts.card(id));
        Stack::new("plugins")
            .children(card.map(|card| self.plugin(card, theme, cx)))
            .children(self.read_again_button(cx))
            .child(self.form.clone())
            .child(self.link(LAYOUT, Word::LayoutTitle.shared(self.lang), cx))
            .into_any_element()
    }

    fn read_again_button(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let target = self.reload_target()?;
        let this = cx.entity().downgrade();
        let button = Button::new(("reload-plugin-settings", target.revision), Word::ReadAgain.shared(self.lang))
            .icon("refresh-cw")
            .size(Size::S)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.read_again(&target, window, cx));
            });
        Some(div().flex().min_w_0().child(div().flex_none().max_w_full()
            .capture_any_mouse_down(|event, window, cx| {
                if event.button == MouseButton::Left
                    && !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
                {
                    window.prevent_default();
                }
            })
            .child(button)).into_any_element())
    }

    pub(super) fn plugin_switch(&self, card: &Card, cx: &Context<Self>) -> Draw {
        let (this, plugin) = (cx.entity().downgrade(), card.plugin.clone());
        let title = said(&card.title, self.lang);
        let label = format!("{title}: {}", Word::PluginOpen.text(self.lang));
        let supported = app_kernel::supports_runtime(card.runtime);
        let is_on = supported && !matches!(card.status, Status::Off { .. });
        let disabled = !supported || self.busy.contains(&plugin);
        draw(move |_, _| {
            let (this, plugin) = (this.clone(), plugin.clone());
            Toggle::new("on", label.clone(), is_on)
                .bare()
                .disabled(disabled)
                .on_change(move |on, window, cx| {
                    let act = if on { Act::TurnOn } else { Act::TurnOff };
                    let _ = this.update(cx, |this, cx| this.act(plugin.clone(), act, window, cx));
                })
                .into_any_element()
        })
    }

    fn plugin(&self, card: &Card, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let title = said(&card.title, lang);
        let (word, tone, detail) = state(card);
        let is_open = self.opened.as_ref() == Some(&card.plugin);
        let good = self.facts.shop.as_ref().and_then(|shop| shop.goods.iter().find(|good| good.id == card.plugin && good.can_update));
        let icon = card
            .icon
            .clone()
            .unwrap_or_else(|| IconSource::Name("puzzle".into()));

        let heading = Stack::new("heading")
            .across()
            .wrap(true)
            .gap(Size::S)
            .child(Text::plain("title", title.clone()).bold(true))
            .child(self.runtime_badge(card.runtime))
            .child(
                Text::plain("version", card.version.clone())
                    .size(Size::Xs)
                    .paint(Tone::Dim),
            )
            .when(word != Word::NodeUnavailable, |heading| heading.child(Badge::text(word.shared(lang)).paint(tone)));
        let about = Stack::new("about")
            .gap(Size::Xs)
            .child(heading)
            .child(
                Text::plain("summary", said(&card.summary, lang))
                    .size(Size::S)
                    .paint(Tone::Dim)
                    .lines(2),
            )
            .when(word == Word::NodeUnavailable, |about| {
                about.child(Text::plain("runtime-state", Word::NodeUnavailable.shared(lang)).size(Size::S).paint(Tone::Warn).lines(3))
            })
            .children(detail.map(|why| {
                Text::plain("why", SharedString::from(why.to_owned()))
                    .size(Size::S)
                    .paint(tone)
                    .lines(3)
            }))
            .children(good.and_then(|good| self.on_its_way(good)));

        let (this, plugin) = (cx.entity().downgrade(), card.plugin.clone());
        let details = Button::icon_only(
            "details",
            if is_open {
                "chevron-up"
            } else {
                "chevron-down"
            },
            format!("{title}: {}", Word::PluginDetails.text(lang)),
        )
        .expanded(is_open)
        .on_press(move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                this.opened = (!is_open).then(|| plugin.clone());
                cx.notify();
            });
        });
        let line = div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme.space(Size::L))
            .child(Icon::new(icon).size(Size::Xl))
            .child(div().flex_1().min_w_0().child(about))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(theme.space(Size::S))
                    .children(good.filter(|good| good.moved.is_none()).and_then(|good| self.update_button(good, cx)))
                    .child(details),
            );
        Stack::new(SharedString::from(card.plugin.clone()))
            .name(title)
            .gap(Size::L)
            .child(line)
            .children(card.services.iter().enumerate().filter_map(|(at, service)| {
                use app_kernel::ServicePhase;
                let (word, tone) = match service.phase {
                    ServicePhase::Ready if !is_open => return None,
                    ServicePhase::Ready => (Word::ServiceReady, Tone::Good),
                    ServicePhase::Starting => (Word::StateStarting, Tone::Info),
                    ServicePhase::Missing => (Word::ServiceMissing, Tone::Warn),
                    ServicePhase::Off => (Word::ServiceOff, Tone::Warn),
                    ServicePhase::Failed => (Word::ServiceFailed, Tone::Danger),
                };
                let provider = service.provider.as_deref().map(|id| {
                    self.facts.card(id).map_or_else(|| id.to_owned(), |p| format!("{} ({id})", said(&p.title, lang)))
                });
                let detail = [Some(service.name.clone()), provider, Some(word.text(lang).to_owned())]
                    .into_iter().flatten().collect::<Vec<_>>().join(" · ");
                Some(Text::plain(("service", at), detail).size(Size::S).paint(tone).lines(4))
            }))
            .when(is_open, |made| made.child(self.more(card, theme, cx)))
            .into_any_element()
    }

    fn more(&self, card: &Card, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let trail = if card.traces.is_empty() {
            Text::plain("nothing", Word::TrailNothing.shared(lang))
                .size(Size::S)
                .paint(Tone::Dim)
                .into_any_element()
        } else {
            let mut traces: Vec<&Trace> = card.traces.iter().collect();
            traces.sort_by_key(|trace| std::cmp::Reverse(trace.last));
            let traces = traces.into_iter().enumerate();
            Stack::new("traces")
                .gap(Size::S)
                .children(traces.map(|(at, trace)| self.trace(at, trace, theme)))
                .into_any_element()
        };
        let trail = Stack::new("trail")
            .title(Word::Trail.shared(lang))
            .fill(Fill::Sunken)
            .padded(Size::L)
            .child(trail);
        let uninstall = |id: &'static str, word: Word, ask: Word, keep_data: bool| {
            let (this, plugin) = (cx.entity().downgrade(), card.plugin.clone());
            Button::new(id, word.shared(lang))
                .style(ButtonStyle::Ghost)
                .tone(Tone::Danger)
                .confirm(ask.shared(lang))
                .disabled(self.busy.contains(&card.plugin))
                .on_press(move |window, cx| {
                    let act = Act::Uninstall { keep_data };
                    let _ = this.update(cx, |this, cx| this.act(plugin.clone(), act, window, cx));
                })
        };
        let away = Stack::new("away")
            .across()
            .wrap(true)
            .gap(Size::S)
            .child(uninstall(
                "uninstall",
                Word::Uninstall,
                Word::UninstallAsk,
                true,
            ))
            .child(uninstall(
                "uninstall-all",
                Word::UninstallAll,
                Word::UninstallAllAsk,
                false,
            ));
        Stack::new("more")
            .gap(Size::M)
            .child(trail)
            .child(away)
            .into_any_element()
    }

    fn trace(&self, at: usize, trace: &Trace, theme: &Theme) -> AnyElement {
        let lang = self.lang;
        let times = format!("{} {}", trace.times, Word::Times.text(lang));
        div()
            .w_full()
            .flex()
            .items_baseline()
            .gap(theme.space(Size::M))
            .child(
                div().flex_none().w(unit(136.0)).child(
                    Text::plain(("did", at), did(trace.did).shared(lang))
                        .size(Size::S)
                        .paint(Tone::Dim),
                ),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Text::plain(("what", at), trace.what.clone())
                        .size(Size::S)
                        .lines(2),
                ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(theme.space(Size::S))
                    .child(
                        Text::plain(("times", at), times)
                            .size(Size::Xs)
                            .paint(Tone::Dim),
                    )
                    .child(
                        TimeText::new(("last", at), Clock::Ago(trace.last))
                            .size(Size::Xs)
                            .paint(Tone::Dim),
                    ),
            )
            .into_any_element()
    }
}
