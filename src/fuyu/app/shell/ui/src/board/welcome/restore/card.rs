use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    icon::Icon,
    unit,
};
use gpui::{
    AnyElement, DispatchPhase, Div, FontWeight, HitboxBehavior, InteractiveElement, IntoElement,
    ParentElement, Pixels, Role, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, canvas, div,
    point, prelude::FluentBuilder, px,
};

use super::{Choice, Press, Restoration, Step};
use crate::{
    board::Word,
    letters::lettered,
    restoration::{Item, Plan, Runtime, State},
};

impl Restoration {
    pub(in crate::board::welcome) fn visible(&self) -> bool {
        match &self.notice.state {
            State::WaitingForMarket | State::Storage | State::Damaged => true,
            State::Ready(plan) => !plan.items.is_empty() || plan.manual > 0,
            State::Starting
            | State::Safe
            | State::Pending
            | State::Missing
            | State::Skipped
            | State::Complete => false,
        }
    }

    pub(in crate::board::welcome) fn sheet(
        &mut self,
        theme: &Theme,
        room: (Pixels, Pixels),
        greeting: Option<AnyElement>,
        board: Option<AnyElement>,
    ) -> AnyElement {
        if self.lang != theme.lang {
            self.lang = theme.lang;
            self.close();
        }
        let owner = self.owner.clone();
        let revision = self.revision;
        let panel = lettered(theme)
            .id("home-restoration")
            .role(Role::Group)
            .aria_label(Word::Restore.text(self.lang))
            .w(room.0)
            .h(room.1)
            .flex()
            .flex_col()
            .on_key_down(move |event, window, cx| {
                let _ = owner.update(cx, |board, cx| board.review_key(revision, event, window, cx));
            });
        let mut sheet = div()
            .id("restore-scroll")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(theme.space(Size::S))
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.scroll)
            .child(self.heading(theme));
        let mut pinned = None;
        if self.expanded()
            && let State::Ready(plan) = &self.notice.state
        {
            sheet = sheet.child(self.list(plan, theme));
            let pin = self.step == Step::Ask(Choice::Skip)
                && (room.1 < px(144.)
                    || self.scroll.bounds_for_item(1).is_some_and(|list| list.size.height > room.1));
            let actions = self.actions(plan, theme, pin);
            if pin {
                sheet = sheet.child(
                    div()
                        .flex_none()
                        .max_w(unit(760.))
                        .px(theme.space(Size::M))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(Word::SkipPrompt.text(self.lang)),
                );
                pinned = Some(actions.py(theme.space(Size::Xs)));
            } else {
                sheet = sheet.child(actions);
            }
        }
        sheet = sheet
            .when_some(greeting, |sheet, greeting| {
                sheet.child(div().flex_none().track_focus(&self.greeting).child(greeting))
            })
            .when_some(board, |sheet, board| sheet.child(self.widgets(board)));
        panel.child(sheet).children(pinned).into_any_element()
    }

    fn widgets(&self, board: AnyElement) -> Div {
        let owner = self.owner.clone();
        let revision = self.revision;
        let edge = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let line = window.line_height();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture
                        || event.modifiers.modified()
                        || !hitbox.should_handle_scroll(window)
                    {
                        return;
                    }
                    let delta = event.delta.pixel_delta(line);
                    if delta.y.abs() <= delta.x.abs() {
                        return;
                    }
                    let _ = owner.update(cx, |board, cx| {
                        let at_start = board.page == 0 && board.down == 0.;
                        let Some(here) = board.current(revision, window, cx) else {
                            return;
                        };
                        let scroll = &here.scroll;
                        let offset = scroll.offset().y;
                        let bottom = -scroll.max_offset().y;
                        if offset <= bottom && !at_start {
                            return;
                        }
                        let next = (offset + delta.y).clamp(bottom, px(0.));
                        if next != offset {
                            scroll.set_offset(point(px(0.), next));
                            cx.stop_propagation();
                            cx.notify();
                        }
                    });
                });
            },
        )
        .absolute()
        .size_full();
        div().relative().flex_none().child(edge).child(board)
    }

    fn button(&self, press: Press, label: impl Into<SharedString>) -> Button {
        let revision = self.revision;
        let owner = self.owner.clone();
        let id = SharedString::from(format!("restore-{:?}-{revision}-{press:?}", owner.entity_id()));
        Button::new(id, label).size(Size::S).on_press(move |window, cx| {
            let _ = owner.update(cx, |board, cx| {
                if let Some(here) = board.current(revision, window, cx) {
                    here.press(press, window, cx);
                }
            });
        })
    }

    fn heading(&self, theme: &Theme) -> Div {
        let lang = self.lang;
        let mut toggle = None;
        let mut icon = "package-open";
        let summary = match &self.notice.state {
            State::Ready(_) if self.step == Step::Sent => Word::AwaitReply.shared(lang),
            State::Ready(plan) => {
                let label = match (plan.items.is_empty(), self.expanded()) {
                    (false, false) => Word::Review,
                    (false, true) => Word::Less,
                    (true, false) => Word::Manual,
                    (true, true) => Word::HideDetails,
                };
                toggle = Some(
                    self.button(Press::Toggle, label.text(lang))
                        .expanded(self.expanded())
                        .icon(if self.expanded() {
                            "chevron-up"
                        } else {
                            "chevron-down"
                        }),
                );
                summary(plan, lang)
            }
            State::WaitingForMarket => Word::AwaitMarket.shared(lang),
            State::Storage | State::Damaged => {
                icon = "circle-alert";
                if self.notice.state == State::Storage {
                    Word::RestoreStorage
                } else {
                    Word::RestoreDamaged
                }
                .shared(lang)
            }
            _ => unreachable!(),
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .track_focus(&self.header)
            .capture_key_down(ignore_repeat)
            .max_w(unit(760.))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.hover)
            .border_1()
            .border_color(theme.colors.edge)
            .gap(theme.space(Size::S))
            .px(theme.space(Size::M))
            .py(theme.space(Size::S))
            .child(Icon::new(icon).paint(Tone::Dim))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(Word::Restore.text(lang)),
                    )
                    .child(detail(theme).child(summary)),
            )
            .children(toggle)
    }

    fn list(&self, plan: &Plan, theme: &Theme) -> Div {
        let count = plan.items.len();
        let lang = self.lang;
        let manual = match lang {
            Lang::Zh => format!("另有 {} 项需自行查找，不在本次补装范围内。", plan.manual),
            Lang::En => format!(
                "Find the other {} separately. This install won’t include them.",
                plan.manual
            ),
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .max_w(unit(760.))
            .px(theme.space(Size::M))
            .gap(theme.space(Size::S))
            .when(count > 0, |made| {
                made.child(
                    div()
                        .id("restore-items")
                        .role(Role::List)
                        .aria_label(Word::Restore.text(lang))
                        .flex()
                        .flex_col()
                        .gap(theme.space(Size::S))
                        .children(plan.items.iter().map(|item| row(item, theme))),
                )
            })
            .when(plan.manual > 0, |made| {
                made.child(detail(theme).child(SharedString::from(if count > 0 {
                    manual
                } else {
                    match lang {
                        Lang::Zh => "没有可直接补装的插件。".to_owned(),
                        Lang::En => "None of these plugins can be installed from this list.".to_owned(),
                    }
                })))
            })
    }

    fn actions(&self, plan: &Plan, theme: &Theme, pinned: bool) -> Div {
        let lang = self.lang;
        let count = plan.items.len();
        let mut footer = div()
            .flex_none()
            .flex()
            .flex_col()
            .max_w(unit(760.))
            .track_focus(&self.footer)
            .capture_key_down(ignore_repeat)
            .gap(theme.space(Size::S))
            .px(theme.space(Size::M))
            .pb(theme.space(Size::S));
        let (first, second) = if let Step::Ask(choice) = self.step {
            let (question, confirm) = match choice {
                Choice::Skip => (Word::SkipPrompt.shared(lang), Word::ConfirmSkip),
                Choice::Install => (
                    match lang {
                        Lang::Zh => format!("本次将补装名单中的 {count} 个插件。").into(),
                        Lang::En if count == 1 => "This will install 1 plugin.".into(),
                        Lang::En => format!("This will install all {count} listed plugins.").into(),
                    },
                    Word::ConfirmRestore,
                ),
            };
            if !pinned {
                footer = footer.child(div().font_weight(FontWeight::SEMIBOLD).child(question.clone()));
            }
            let button = |press, word: Word| {
                self.button(press, word.text(lang)).when(choice == Choice::Skip, |button| {
                    button.explain(question.clone()).without_tooltip()
                })
            };
            (
                Some(button(Press::Cancel, Word::Cancel)),
                Some(button(Press::Confirm, confirm).style(ButtonStyle::Primary)),
            )
        } else {
            let install = (count > 0 && self.notice.confirm.is_some()).then(|| {
                let label = match lang {
                    Lang::Zh => format!("补装 {count} 个"),
                    Lang::En => format!("Install {count}"),
                };
                self.button(Press::Install, label).style(ButtonStyle::Primary)
            });
            let skip = self
                .notice
                .skip
                .as_ref()
                .map(|_| self.button(Press::Skip, Word::SkipRestore.text(lang)));
            (install, skip)
        };
        footer.child(
            div()
                .flex()
                .flex_wrap()
                .gap(theme.space(Size::S))
                .when_some(first, |buttons, button| {
                    buttons.child(div().track_focus(&self.first).child(button))
                })
                .when_some(second, |buttons, button| {
                    buttons.child(
                        div()
                            .track_focus(&self.second)
                            .when(matches!(self.step, Step::Ask(_)), |button| {
                                button.capture_any_mouse_down(|event, _, cx| {
                                    if event.button == gpui::MouseButton::Left && event.click_count > 1 {
                                        cx.stop_propagation();
                                    }
                                })
                            })
                            .child(button),
                    )
                }),
        )
    }
}

fn detail(theme: &Theme) -> Div {
    div()
        .text_size(theme.text_size(Size::S))
        .line_height(theme.line_height(Size::S))
        .text_color(theme.colors.dim)
}

fn row(item: &Item, theme: &Theme) -> impl IntoElement {
    let runtime = match item.runtime {
        Runtime::Rust => Word::RustPlugin,
        Runtime::Node => Word::NodePlugin,
    }
    .text(theme.lang);
    let label = SharedString::from(format!("{}, {}, {}", item.label, runtime, item.id));
    div()
        .id(SharedString::from(item.id.clone()))
        .role(Role::ListItem)
        .aria_label(label)
        .flex()
        .flex_none()
        .flex_col()
        .border_b_1()
        .border_color(theme.colors.line)
        .pb(theme.space(Size::S))
        .child(
            div()
                .flex()
                .items_start()
                .gap(theme.space(Size::S))
                .child(
                    div()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(item.label.clone())),
                )
                .child(Badge::text(runtime).paint(Tone::Dim)),
        )
        .child(detail(theme).child(SharedString::from(item.id.clone())))
}

fn summary(plan: &Plan, lang: Lang) -> SharedString {
    let count = plan.items.len();
    let manual = plan.manual;
    match (lang, count, manual) {
        (Lang::Zh, 0, _) => format!("{manual} 项需自行查找"),
        (Lang::Zh, _, 0) => format!("可补装 {count} 个插件"),
        (Lang::Zh, _, _) => format!("可补装 {count} 个插件，另有 {manual} 项需自行查找"),
        (Lang::En, 0, _) => format!("{manual} to find manually"),
        (Lang::En, _, 0) => format!("{count} available to install"),
        (Lang::En, _, _) => format!("{count} available to install · {manual} to find manually"),
    }
    .into()
}

fn ignore_repeat(event: &gpui::KeyDownEvent, _: &mut gpui::Window, cx: &mut gpui::App) {
    if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
        cx.stop_propagation();
    }
}
