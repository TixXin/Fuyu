use std::{rc::Rc, time::Instant};

use app_kit::{
    Lang, PopupStack, Radius, Size, Theme, Tone,
    button::Button,
    icon::{Icon, IconSource},
    stage,
};
use app_shell_core::{
    board::size::{PADDING_X, PADDING_Y},
    desktop::{
        frame::Frame,
        resize::{Grip, Side},
    },
};
use gpui::{
    AnyElement, Context, CursorStyle, DispatchPhase, Div, ExternalPaths, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, WeakEntity, Window, canvas, div, prelude::FluentBuilder,
    px,
};

use super::{Desktop, DesktopDeed, DesktopHost, hand::Act, words::Word};
use crate::{
    board::{Piece, WidgetKind},
    host::Standing,
    letters::lettered,
    words::Word as Shared,
};

const EDGE: f32 = 6.0;
const CORNER: f32 = 12.0;
const LOW: f64 = 112.0;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    pub(super) piece: Piece,
    pub(super) frame: Frame,
    pub(super) kind: Option<WidgetKind>,
    pub(super) is_ready: bool,
    pub(super) is_carried: bool,
    pub(super) is_locked: bool,
    pub(super) temporary: bool,
    pub(super) hiding: Hiding,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Hiding {
    #[default]
    Unasked,
    Pending,
    Done,
    Refused,
}

impl Shown {
    fn standing(&self) -> Option<Standing> {
        match &self.kind {
            Some(kind) => Some(kind.standing),
            None => (!self.is_ready).then_some(Standing::Starting),
        }
    }

    pub(super) fn is_drawn(&self) -> bool {
        self.kind.is_some()
    }

    fn said(&self, lang: Lang) -> Option<&'static str> {
        said(self.standing(), lang).or_else(|| (self.hiding == Hiding::Refused).then(|| Word::Exposed.text(lang)))
    }
}

pub struct Sheet {
    pub(super) desktop: WeakEntity<Desktop>,
    host: Rc<dyn DesktopHost>,
    pub(super) shown: Shown,
    pub(super) pressed: Option<Instant>,
    pub(super) popups: PopupStack,
}

const GRIPS: [(Option<Side>, Option<Side>, CursorStyle); 8] = {
    use CursorStyle::{
        ResizeLeftRight as Flat, ResizeUpDown as Tall, ResizeUpLeftDownRight as Down,
        ResizeUpRightDownLeft as Up,
    };
    use Side::{End, Start};
    [
        (Some(Start), None, Flat),
        (Some(End), None, Flat),
        (None, Some(Start), Tall),
        (None, Some(End), Tall),
        (Some(Start), Some(Start), Down),
        (Some(End), Some(End), Down),
        (Some(End), Some(Start), Up),
        (Some(Start), Some(End), Up),
    ]
};

fn edge(across: Option<Side>, down: Option<Side>) -> Div {
    let long = |side: Option<Side>, other: Option<Side>| match (side, other) {
        (Some(_), Some(_)) => Some(CORNER),
        (Some(_), None) => Some(EDGE),
        (None, _) => None,
    };
    let made = div().absolute();
    let made = match (across, long(across, down)) {
        (Some(Side::Start), Some(wide)) => made.left_0().w(px(wide)),
        (Some(Side::End), Some(wide)) => made.right_0().w(px(wide)),
        _ => made.left(px(CORNER)).right(px(CORNER)),
    };
    match (down, long(down, across)) {
        (Some(Side::Start), Some(tall)) => made.top_0().h(px(tall)),
        (Some(Side::End), Some(tall)) => made.bottom_0().h(px(tall)),
        _ => made.top(px(CORNER)).bottom(px(CORNER)),
    }
}

impl Sheet {
    pub(super) fn new(
        desktop: WeakEntity<Desktop>,
        host: Rc<dyn DesktopHost>,
        shown: Shown,
    ) -> Self {
        Self {
            desktop,
            host,
            shown,
            pressed: None,
            popups: PopupStack::default(),
        }
    }

    pub(super) fn set(&mut self, shown: Shown, cx: &mut Context<Self>) {
        self.shown = shown;
        cx.notify();
    }

    fn grab(&self, act: Act, cx: &mut Context<Self>) {
        let id = self.shown.piece.id.clone();
        drop(
            self.desktop
                .update(cx, |desktop, cx| desktop.grab(&id, act, cx)),
        );
    }

    fn ask_menu(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let (id, lang) = (self.shown.piece.id.clone(), Theme::of(cx).lang);
        let asked = self.desktop.update(cx, |desktop, cx| {
            let rows = desktop.rows(&id, window.window_handle(), lang, cx);
            (rows, Rc::clone(&desktop.eyes.menu))
        });
        if let Ok((rows, menu)) = asked && !rows.is_empty() {
            menu(rows, window, cx);
        }
    }

    fn grips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.shown.is_locked {
            return Vec::new();
        }
        let grip = |(at, (across, down, cursor))| {
            let act = Act::Resize(Grip { across, down });
            let press = cx.listener(move |sheet, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                sheet.grab(act, cx);
            });
            edge(across, down)
                .id(("grip", at))
                .cursor(cursor)
                .block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, press)
                .into_any_element()
        };
        GRIPS.into_iter().enumerate().map(grip).collect()
    }

    fn content(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let standing = self.shown.standing();
        let Some(text) = self.shown.said(theme.lang) else {
            if self.shown.hiding == Hiding::Pending {
                return div().into_any_element();
            }
            let (piece, scale) = (&self.shown.piece, f64::from(self.shown.piece.scale));
            let inside = app_kit::smaller(piece.scale, self.host.widget(piece, window, cx));
            let (wide, tall) = (piece.room.width, piece.room.height);
            return div()
                .absolute()
                .left(px((PADDING_X - 1.0) as f32))
                .top(px((PADDING_Y - 1.0) as f32))
                .w(px((f64::from(wide) * scale) as f32))
                .h(px((f64::from(tall) * scale) as f32))
                .overflow_hidden()
                .child(inside)
                .into_any_element();
        };
        let kind = self.shown.kind.as_ref();
        let is_starting = standing == Some(Standing::Starting);
        let icon = match kind {
            _ if is_starting => IconSource::Name("loader-circle".into()),
            Some(kind) => kind.icon.clone(),
            None => IconSource::Name("unplug".into()),
        };
        let stuck = kind.filter(|kind| kind.standing == Standing::Stuck);
        let retry = stuck.map(|kind| {
            let (desktop, plugin) = (self.desktop.clone(), kind.plugin.clone());
            Button::new("retry", Shared::Retry.text(theme.lang))
                .size(Size::Xs)
                .on_press(move |_, cx| {
                    let plugin = plugin.clone();
                    let deed = DesktopDeed::Retry { plugin };
                    drop(desktop.update(cx, |desktop, cx| desktop.tell(deed, cx)));
                })
        });
        let line = div().max_w_full().truncate();
        div()
            .absolute()
            .size_full()
            .p(theme.space(Size::S))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme.space(Size::Xs))
            .text_center()
            .when(self.shown.frame.height >= LOW, |made| {
                let icon = Icon::new(icon).size(Size::M).paint(Tone::Dim);
                made.child(icon.spin(is_starting))
            })
            .children(kind.map(|kind| line.child(kind.title.clone())))
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(theme.text_size(Size::Xs))
                    .line_height(theme.line_height(Size::Xs))
                    .text_color(theme.colors.dim)
                    .child(text),
            )
            .children(retry)
            .into_any_element()
    }
}

fn said(standing: Option<Standing>, lang: Lang) -> Option<&'static str> {
    match standing {
        Some(Standing::Ready) => None,
        Some(Standing::Starting) => Some(Shared::Starting.text(lang)),
        Some(Standing::Stuck) => Some(Shared::Stuck.text(lang)),
        None => Some(Word::Gone.text(lang)),
    }
}

fn followed(desktop: &WeakEntity<Desktop>) -> impl IntoElement {
    let (moving, ending) = (desktop.clone(), desktop.clone());
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    let is_down = event.pressed_button == Some(MouseButton::Left);
                    drop(moving.update(cx, |desktop, cx| match is_down {
                        true => desktop.carry(cx),
                        false => desktop.drop_it(cx),
                    }));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    drop(ending.update(cx, |desktop, cx| desktop.drop_it(cx)));
                }
            });
        },
    )
    .absolute()
    .size_full()
}

impl Render for Sheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let is_carried = self.shown.is_carried;
        let kind = self.shown.kind.as_ref();
        let name = kind.map_or_else(|| Word::Card.shared(theme.lang), |kind| kind.title.clone());
        let border = if is_carried || self.shown.temporary {
            colors.accent
        } else {
            colors.line
        };
        let press = cx.listener(|sheet, _: &MouseDownEvent, window, cx| {
            if !Self::is_text(window, cx) {
                sheet.grab(Act::Move, cx);
            }
        });
        let touched = cx.listener(|sheet, _: &MouseDownEvent, window, cx| {
            let id = sheet.shown.piece.id.clone();
            drop(sheet.desktop.update(cx, |desktop, cx| desktop.touched(&id, cx)));
            sheet.pressed(window, cx);
        });
        self.popups.clear();
        self.look_at_keys(window, cx);
        let shield = || {
            div()
                .absolute()
                .size_full()
                .block_mouse_except_scroll()
                .cursor_grabbing()
        };
        let state = self.shown.said(theme.lang);
        let takes = state.is_none()
            && self.shown.hiding != Hiding::Pending
            && self.host.takes_files(&self.shown.piece, cx);
        let content = self.content(&theme, window, cx);
        let grips = self.grips(cx);
        let card = lettered(&theme)
            .id("desktop widget")
            .role(Role::Group)
            .aria_label(name)
            .when_some(state, gpui::StatefulInteractiveElement::aria_description)
            .size_full()
            .relative()
            .overflow_hidden()
            .rounded(theme.radius(Radius::Large))
            .border_1()
            .border_color(border)
            .bg(colors.card)
            .capture_any_mouse_down(touched)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, press)
            .on_mouse_down(MouseButton::Right, cx.listener(Self::ask_menu))
            .when(takes, |made| {
                let accent = colors.accent;
                made.drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(accent))
                    .on_drop(cx.listener(|sheet, paths: &ExternalPaths, _, cx| {
                        sheet.host.files_dropped(&sheet.shown.piece, paths.paths().to_vec(), cx);
                    }))
            })
            .child(content)
            .children(grips)
            .when(is_carried, |made| made.child(shield()))
            .child(followed(&self.desktop));
        stage(theme, card).track_popups(Some(self.popups.clone()))
    }
}
