use std::{mem, sync::Arc};

use app_kernel::{Status, Why};
use app_kit::{
    Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    stack::{Fill, Stack},
    text::Text,
    toggle::Toggle,
    unit,
};
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Role, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Task, WeakEntity, Window, div, point, px, transparent_black,
};

use super::{FreshSettings, body::headed, pages};
use crate::{Answer, Level, Reopen, Step, Word, spec::said, trouble::BLOCKS};

const REPORT: f32 = 280.0;
const LINE: f32 = 40.0;

#[derive(Default)]
pub(super) struct Helping {
    report: Option<SharedString>,
    touched: bool,
    answer: Option<Answer>,
    is_busy: bool,
    is_copied: bool,
    scroll: ScrollHandle,
    reading: Option<Task<()>>,
}

fn press(
    this: WeakEntity<FreshSettings>,
    act: impl Fn(&mut FreshSettings, &mut Window, &mut Context<FreshSettings>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        let _ = this.update(cx, |this, cx| act(this, window, cx));
    }
}

fn buttons(buttons: Vec<Button>) -> Stack {
    Stack::new("buttons")
        .across()
        .wrap(true)
        .gap(Size::S)
        .children(buttons)
}

impl FreshSettings {
    pub(super) fn read_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.helping.is_copied = false;
        let reading = self.source.report(self.helping.touched);
        self.helping.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let report = cx.background_spawn(reading).await;
            let _ = this.update_in(cx, |this, _, cx| {
                this.helping.report = Some(report.into());
                cx.notify();
            });
        }));
    }

    fn reopen(&mut self, how: Reopen, cx: &mut Context<Self>) {
        if let Err(why) = self.source.reopen(how) {
            self.say_problem(Word::NotDone, &why, cx);
        }
    }

    fn find_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if mem::replace(&mut self.helping.is_busy, true) {
            return;
        }
        self.problem = None;
        cx.notify();
        let searching = self.source.search(step);
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_spawn(searching).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.helping.is_busy = false;
                match done {
                    Ok(answer) => {
                        let before = this.known.facts.trouble.step.unwrap_or_default();
                        let looking = answer == Answer::Looking;
                        Arc::make_mut(&mut this.known.facts).trouble.step = looking.then_some(before + 1);
                        this.helping.answer = Some(answer);
                    }
                    Err(why) => this.say_problem(Word::NotDone, &why, cx),
                }
                this.reload(cx);
                this.read_report(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn include_touched(&mut self, touched: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.helping.touched = touched;
        self.read_report(window, cx);
        cx.notify();
    }

    fn copy_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.helping.report.clone() else {
            return;
        };
        let source = Arc::clone(&self.source);
        cx.spawn_in(window, async move |this, cx| {
            let given = text.clone();
            let copied = cx
                .background_spawn(async move { source.copy_unrecorded(&given) })
                .await;
            let _ = this.update_in(cx, |this, _, cx| {
                if !copied {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                }
                this.helping.is_copied = this.helping.report.as_ref() == Some(&text);
                cx.notify();
            });
        })
        .detach();
    }

    fn scroll_report(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let scroll = &self.helping.scroll;
        let (at, most) = (scroll.offset(), scroll.max_offset().y.abs());
        let (down, screen) = (-at.y, scroll.bounds().size.height * 0.9);
        let next = match event.keystroke.key.as_str() {
            "up" => down - px(LINE),
            "down" => down + px(LINE),
            "pageup" => down - screen,
            "pagedown" => down + screen,
            "home" => px(0.0),
            "end" => most,
            _ => return,
        };
        scroll.set_offset(point(at.x, -next.clamp(px(0.0), most)));
        cx.stop_propagation();
        cx.notify();
    }

    fn block(&self, at: usize) -> Stack {
        let (_, help) = BLOCKS[at];
        Stack::new(("block", at))
            .fill(Fill::Card)
            .padded(Size::L)
            .gap(Size::M)
            .child(
                Text::plain("help", help.shared(self.panels.lang))
                    .size(Size::S)
                    .paint(Tone::Dim),
            )
    }

    fn line(&self, id: &'static str, word: Word, tone: Tone) -> Text {
        Text::plain(id, word.shared(self.panels.lang)).paint(tone)
    }

    fn mode(&self, cx: &Context<Self>) -> Stack {
        let lang = self.panels.lang;
        let trouble = &self.known.facts.trouble;
        let button = |id: &'static str, word: Word, how: Reopen| {
            let this = cx.entity().downgrade();
            Button::new(id, word.shared(lang))
                .on_press(press(this, move |this, _, cx| this.reopen(how, cx)))
        };
        let made = self.block(0);
        let Some(safe) = trouble.safe else {
            let missing = self.loaded && !trouble.is_running;
            let (state, usual) = if missing {
                let again = button("usual", Word::ReopenAgain, Reopen::Usual);
                let state = self.line("state", Word::PluginsNotRunning, Tone::Danger);
                (state, Some(again))
            } else {
                (self.line("state", Word::ModeUsual, Tone::Plain), None)
            };
            let mut both: Vec<Button> = usual.into_iter().collect();
            both.push(button("safe", Word::ReopenSafe, Reopen::Safe));
            return made.child(state).child(buttons(both));
        };
        let state = match safe.level {
            Level::Official => Word::ModeOfficial,
            Level::Nothing => Word::ModeNothing,
        };
        let why = if safe.crashed {
            Word::ModeCrashed
        } else {
            Word::ModeAsked
        };
        made.child(self.line("state", state, Tone::Warn))
            .child(self.line("why", why, Tone::Dim).size(Size::S))
            .child(buttons(vec![
                button("usual", Word::ReopenUsual, Reopen::Usual).style(ButtonStyle::Primary),
                button("safe", Word::ReopenSafe, Reopen::Safe),
            ]))
    }

    fn named(&self, plugin: &str) -> SharedString {
        let mut cards = self.known.facts.cards.iter();
        cards.find(|card| card.plugin == plugin).map_or_else(
            || plugin.to_owned().into(),
            |card| said(&card.title, self.panels.lang),
        )
    }

    fn search_block(&self, cx: &Context<Self>) -> Stack {
        let lang = self.panels.lang;
        let busy = self.helping.is_busy;
        let button = |id: &'static str, word: Word, step: Step| {
            let this = cx.entity().downgrade();
            Button::new(id, word.shared(lang))
                .disabled(busy)
                .on_press(press(this, move |this, window, cx| {
                    this.find_step(step, window, cx)
                }))
        };
        let made = self.block(1);
        if self.loaded && !self.known.facts.trouble.is_running {
            return made.child(self.line("state", Word::PluginsNotRunning, Tone::Dim));
        }
        let is_on = |status: &Status| {
            let paused = Status::Off {
                why: Some(Why::Paused),
            };
            !matches!(status, Status::Off { .. }) || *status == paused
        };
        let nothing_on = !self.known.facts.cards.iter().any(|card| {
            app_kernel::supports_runtime(card.runtime) && is_on(&card.status)
        });
        if let Some(step) = self.known.facts.trouble.step {
            let asks = Word::FindStep.text(lang).replace("{}", &step.to_string());
            let hidden = self.known.facts.trouble.safe.is_some();
            return made
                .child(Text::plain("state", asks).bold(true))
                .children(hidden.then(|| {
                    self.line("hidden", Word::FindInSafe, Tone::Warn)
                        .size(Size::S)
                }))
                .child(buttons(vec![
                    button("still", Word::FindStill, Step::StillThere),
                    button("gone", Word::FindGone, Step::Gone).disabled(busy || hidden),
                    button("stop", Word::FindStop, Step::Stop).style(ButtonStyle::Ghost),
                ]));
        }
        let again = button("begin", Word::FindAgain, Step::Begin).disabled(busy || nothing_on);
        match &self.helping.answer {
            Some(Answer::Found(plugin)) => {
                let found = Word::FindFound.text(lang);
                let found = found.replace("{}", &self.named(plugin));
                let (this, plugin) = (cx.entity().downgrade(), plugin.clone());
                let open = Button::new("open", Word::FindOpen.shared(lang)).on_press(press(
                    this,
                    move |this, window, cx| {
                        this.enter(pages::plugin_page(&plugin).into(), window, cx);
                    },
                ));
                made.child(Text::plain("state", found).bold(true))
                    .child(buttons(vec![open, again]))
            }
            Some(Answer::NoPlugin) => made
                .child(self.line("state", Word::FindNoPlugin, Tone::Plain))
                .child(buttons(vec![again])),
            _ if nothing_on && self.loaded => {
                made.child(self.line("state", Word::FindNothingOn, Tone::Dim))
            }
            _ => made.child(buttons(vec![
                button("begin", Word::FindStart, Step::Begin).disabled(busy || nothing_on),
            ])),
        }
    }

    fn report_block(&self, theme: &Theme, cx: &Context<Self>) -> Stack {
        let lang = self.panels.lang;
        let this = cx.entity().downgrade();
        let touched = Toggle::new(
            "touched",
            Word::DiagnosticsTouched.shared(lang),
            self.helping.touched,
        )
        .hint(Word::DiagnosticsTouchedHelp.shared(lang))
        .on_change(move |on, window, cx| {
            let _ = this.update(cx, |this, cx| this.include_touched(on, window, cx));
        });
        let (icon, word, tone) = if self.helping.is_copied {
            ("check", Word::DiagnosticsCopied, Tone::Good)
        } else {
            ("copy", Word::DiagnosticsCopy, Tone::Plain)
        };
        let copy = Button::new("copy", word.shared(lang))
            .icon(icon)
            .tone(tone)
            .disabled(self.helping.report.is_none())
            .on_press(press(cx.entity().downgrade(), Self::copy_report));
        let shown = match &self.helping.report {
            None => self
                .line("reading", Word::DiagnosticsReading, Tone::Dim)
                .into_any_element(),
            Some(report) => {
                let focus = theme.colors.focus;
                div()
                    .id("report")
                    .role(Role::Code)
                    .aria_label(report.clone())
                    .focusable()
                    .tab_stop(true)
                    .w_full()
                    .min_w_0()
                    .max_h(unit(REPORT))
                    .overflow_y_scroll()
                    .track_scroll(&self.helping.scroll)
                    .p(theme.space(Size::M))
                    .rounded(theme.radius(Radius::Medium))
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |style| style.border_color(focus))
                    .bg(theme.colors.sunken)
                    .font_family(theme.mono.clone())
                    .on_key_down(cx.listener(Self::scroll_report))
                    .child(
                        Text::plain("words", report.clone())
                            .size(Size::S)
                            .selectable(true),
                    )
                    .into_any_element()
            }
        };
        self.block(2)
            .child(super::body::flush(touched))
            .child(shown)
            .child(buttons(vec![copy]))
    }

    pub(super) fn trouble_page(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        Stack::new("trouble")
            .gap(Size::L)
            .children([self.mode(cx), self.search_block(cx), self.report_block(theme, cx)].into_iter().zip(BLOCKS)
                .map(|(card, (title, _))| headed(title.shared(self.panels.lang), card, theme)))
            .into_any_element()
    }
}
