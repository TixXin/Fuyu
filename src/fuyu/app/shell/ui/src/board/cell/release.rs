use std::rc::Rc;

use app_kit::input::{MenuActivity, MenuSample};
use app_shell_core::board::grid::Room;
use gpui::{
    AnyWindowHandle, App, Context, Div, Entity, EntityId, InteractiveElement, MouseButton,
    Subscription, WeakEntity, Window,
};

use super::super::{Board, Mode, Spot, visibility::Target};

pub(super) struct Buttons {
    pub(super) board: WeakEntity<Board>,
    target: Option<Target>,
    pending: Entity<Pending>,
}

#[derive(Default)]
struct Pending {
    sample: Option<MenuSample>,
    mouse: Option<Press>,
    key: Option<Press>,
    cancelled: bool,
}

struct Press {
    target: Target,
    window: AnyWindowHandle,
    menu: EntityId,
    sample: MenuSample,
    room: Room,
    down: f64,
    spot: Spot,
    _watch: [Subscription; 3],
}

impl Press {
    fn current(&self, board: &Board, cx: &App) -> bool {
        matches!(&board.mode, Mode::Island { bound, menu, .. }
            if *bound == self.window && menu.entity_id() == self.menu && !menu.read(cx).is_open())
            && board.board_room() == self.room
            && board.down == self.down
            && board.spots.get(self.target.id()) == Some(&self.spot)
            && self.target.current(board)
    }
}

impl Pending {
    fn cancel(&mut self) {
        self.mouse = None;
        self.key = None;
    }

    fn check(&mut self, board: &Board, cx: &App) {
        self.mouse.take_if(|press| !press.current(board, cx));
        self.key.take_if(|press| !press.current(board, cx));
    }
}

impl Buttons {
    pub(super) fn new(
        board: &Board,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Board>,
    ) -> Rc<Self> {
        let key = format!("edit-buttons-{id}");
        Rc::new(Self {
            board: cx.weak_entity(),
            target: board.menu_target(id),
            pending: window.use_keyed_state(key, cx, |_, _| Pending::default()),
        })
    }

    fn start(&self, sample: MenuSample, window: &mut Window, cx: &mut App) -> Option<Press> {
        if sample.check(window, cx) != MenuActivity::Idle {
            return None;
        }
        let board = self.board.upgrade()?;
        let target = self.target.as_ref()?;
        if !board.update(cx, |board, cx| self.visible(board, window, cx)) {
            return None;
        }
        self.pending.update(cx, |_, cx| {
            let view = board.read(cx);
            Some(Press {
                target: target.clone(),
                window: window.window_handle(),
                menu: view.menu()?.entity_id(),
                sample,
                room: view.board_room(),
                down: view.down,
                spot: *view.spots.get(target.id())?,
                _watch: [
                    cx.observe(&board, |pending, board, cx| pending.check(board.read(cx), cx)),
                    cx.observe_window_visibility(window, |pending, _, _, _| pending.cancel()),
                    cx.observe_window_display(window, |pending, _, _| pending.cancel()),
                ],
            })
        })
    }

    fn release(&self, key: bool, window: &Window, cx: &mut App) {
        let Some(board) = self.board.upgrade() else { return };
        self.pending.update(cx, |pending, cx| {
            let press = if key { pending.key.take() } else { pending.mouse.take() };
            pending.cancelled = press.is_none_or(|press| {
                press.sample.check(window, cx) != MenuActivity::Idle
                    || !press.current(board.read(cx), cx)
            });
            if pending.cancelled {
                let state = cx.entity();
                cx.defer(move |cx| state.update(cx, |pending, _| pending.cancelled = false));
            }
        });
    }

    pub(super) fn track(self: &Rc<Self>, strip: Div) -> Div {
        let sampled = self.pending.clone();
        let (down, up) = (self.clone(), self.clone());
        let (key_down, key_up) = (self.clone(), self.clone());
        let outside = self.pending.clone();
        strip
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button == MouseButton::Left {
                    let sample = MenuSample::take(window, cx);
                    sampled.update(cx, |pending, _| pending.sample = Some(sample));
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let sample = down
                    .pending
                    .update(cx, |pending, _| pending.sample.take())
                    .unwrap_or_else(|| MenuSample::take(window, cx));
                let press = down.start(sample, window, cx);
                down.pending.update(cx, |pending, _| pending.mouse = press);
            })
            .capture_any_mouse_up(move |event, window, cx| {
                if event.button == MouseButton::Left {
                    up.release(false, window, cx);
                }
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                if outside.read(cx).mouse.is_some() {
                    let outside = outside.clone();
                    cx.defer(move |cx| outside.update(cx, |pending, _| pending.mouse = None));
                }
            })
            .on_key_down(move |event, window, cx| {
                let key = &event.keystroke;
                if !event.is_held
                    && !key.modifiers.modified()
                    && matches!(key.key.as_str(), "enter" | "space")
                {
                    let sample = MenuSample::take(window, cx);
                    let press = key_down.start(sample, window, cx);
                    key_down.pending.update(cx, |pending, _| pending.key = press);
                }
            })
            .capture_key_up(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    key_up.release(true, window, cx);
                }
            })
    }

    fn visible(&self, board: &mut Board, window: &Window, cx: &App) -> bool {
        board.is_editing
            && matches!(&board.mode, Mode::Island { bound, menu, .. }
                if *bound == window.window_handle() && !menu.read(cx).is_open())
            && self.target.as_ref().is_some_and(|target| {
                target.current(board) && board.card_visible(target.index(), window, cx)
            })
    }

    pub(super) fn accept(&self, board: &mut Board, window: &Window, cx: &App) -> Option<&str> {
        if self.pending.read(cx).cancelled || !self.visible(board, window, cx) {
            return None;
        }
        Some(self.target.as_ref()?.id())
    }
}
