use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use app_kit::{DragOut, Radius, Theme};
use app_shell_core::board::{grid::Room, layout::Layout};
use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, DragMoveEvent, ExternalPaths, FileDropEvent,
    Hitbox, HitboxBehavior, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, ParentElement, Pixels, Styled, Window, canvas, div, px,
};

use super::{Board, Mode, Piece, menu_source::Source, view::Scene, visibility::Target};

struct Card {
    hit: Hitbox,
    target: Target,
    source: Source,
}

#[derive(Clone, Default)]
pub(super) struct Cards {
    shown: Rc<Cell<bool>>,
    hits: Rc<RefCell<Vec<Card>>>,
}

impl Cards {
    pub(super) fn show(&self, shown: bool) {
        self.shown.set(shown);
    }

    pub(super) fn card(&self, target: Target, source: Source) -> impl IntoElement + use<> {
        let hits = self.hits.clone();
        canvas(
            |bounds, window, _| {
                window.insert_hitbox(bounds.dilate(px(1.0)), HitboxBehavior::Normal)
            },
            move |_, hit, _, _| {
                hits.borrow_mut().push(Card {
                    hit,
                    target,
                    source,
                })
            },
        )
        .absolute()
        .size_full()
    }

    fn hit(&self, window: &Window, radius: Pixels) -> Option<(usize, Bounds<Pixels>)> {
        let position = window.mouse_position();
        let hits = self.hits.borrow();
        let card = hits.iter().rev().find(|card| card.hit.is_hovered(window))?;
        let bounds = card.hit.bounds;
        let dx =
            (radius - (position.x - bounds.left()).min(bounds.right() - position.x)).max(px(0.0));
        let dy =
            (radius - (position.y - bounds.top()).min(bounds.bottom() - position.y)).max(px(0.0));
        (f32::from(dx).hypot(f32::from(dy)) <= f32::from(radius))
            .then_some((card.target.index(), bounds))
    }
}

struct Frame {
    window: AnyWindowHandle,
    viewport: Bounds<Pixels>,
    scale: f32,
    radius: Pixels,
    room: Room,
    down: f64,
    turn: usize,
    layout: Layout,
    cards: Cards,
    menu: Option<gpui::EntityId>,
}

impl Frame {
    fn current(&self, board: &Board, window: &Window, cx: &App) -> bool {
        let Mode::Island { bound, menu, .. } = &board.mode else {
            return false;
        };
        self.cards.shown.get()
            && self.window == *bound
            && *bound == window.window_handle()
            && self.menu == Some(menu.entity_id())
            && !menu.read(cx).is_open()
            && self.viewport == window.fully_visible_bounds()
            && self.scale == window.scale_factor()
            && self.room == board.board_room()
            && self.down == board.down
            && self.turn == board.turned
            && self.layout == board.layout
    }
}

struct Drag {
    original: Rc<Frame>,
    payload: *const ExternalPaths,
    last: Option<(usize, Bounds<Pixels>)>,
}

impl Drag {
    fn landing(&self, frame: &Frame, board: &Board, window: &Window, cx: &App) -> Option<Piece> {
        let first = &self.original;
        let position = window.mouse_position();
        if DragOut::is_on(cx)
            || !board.is_shown
            || board.is_editing
            || !board.focus.is_rendered(window)
            || !first.viewport.contains(&position)
            || !first.current(board, window, cx)
            || !frame.current(board, window, cx)
        {
            return None;
        }
        let hit = frame.cards.hit(window, frame.radius)?;
        let (index, bounds) = hit;
        if self.last != Some(hit) {
            return None;
        }
        let cards = first.cards.hits.borrow();
        let card = cards.iter().find(|card| card.target.index() == index)?;
        let target = &card.target;
        if card.hit.bounds != bounds
            || !card.hit.content_mask.bounds.contains(&position)
            || !target.current(board)
            || !card.source.current(board, target)
        {
            return None;
        }
        let current = board.menu_target(target.id())?;
        if !current.current(board)
            || current.key != target.key
            || board.painted_source(&current).is_none()
        {
            return None;
        }
        board.piece(target.id())
    }
}

impl Board {
    pub(super) fn receive_files(
        &self,
        body: AnyElement,
        scene: Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let frame = Rc::new(Frame {
            window: window.window_handle(),
            viewport: window.fully_visible_bounds(),
            scale: window.scale_factor(),
            radius: Theme::of(cx)
                .radius(Radius::Large)
                .to_pixels(window.rem_size()),
            room: self.board_room(),
            down: self.down,
            turn: self.turned,
            layout: scene.layout,
            cards: scene.files,
            menu: self
                .menu()
                .filter(|menu| !menu.read(cx).is_open())
                .map(|menu| menu.entity_id()),
        });
        let key = ("board-files", cx.entity_id());
        let active = window.use_keyed_state(key, cx, |_, _| Cell::new(None::<Drag>));
        let moving = active.clone();
        let over = frame.clone();
        let board = cx.weak_entity();
        let accepted = Rc::new(Cell::new(None));
        let ready = accepted.clone();
        let guard = canvas(
            |_, window, _| window.content_mask().bounds,
            move |area, clip, window, _| {
                let reset = active.clone();
                window.on_mouse_event(move |_: &FileDropEvent, phase, _, cx| {
                    if phase.capture() {
                        reset.read(cx).take();
                    }
                });
                let reset = active.clone();
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        reset.read(cx).take();
                    }
                });
                window.on_mouse_event(move |up: &MouseUpEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }
                    ready.take();
                    let Some(drag) = active.read(cx).take() else {
                        return;
                    };
                    if !cx.has_active_drag() || !area.intersect(&clip).contains(&up.position) {
                        return;
                    }
                    if up.button == MouseButton::Left
                        && let Some(board) = board.upgrade()
                        && let Some(piece) = drag.landing(&frame, board.read(cx), window, cx)
                    {
                        ready.set(Some((drag.payload, piece)));
                    } else {
                        cx.stop_active_drag(window);
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let board = cx.weak_entity();
        div()
            .relative()
            .w(px(self.room.width as f32))
            .h(px(self.room.height as f32))
            .on_drag_move(move |event: &DragMoveEvent<ExternalPaths>, window, cx| {
                let payload = std::ptr::from_ref(event.drag(cx));
                let active = moving.read(cx);
                let original = active
                    .take()
                    .filter(|drag| drag.payload == payload)
                    .map_or_else(|| over.clone(), |drag| drag.original);
                active.set(Some(Drag {
                    original,
                    payload,
                    last: over.cards.hit(window, over.radius),
                }));
            })
            .on_drop(move |paths: &ExternalPaths, _, cx| {
                let Some((original, piece)) = accepted.take() else {
                    return;
                };
                if !std::ptr::eq(original, paths) || paths.paths().is_empty() {
                    return;
                }
                let Some(board) = board.upgrade() else { return };
                let host = board.read(cx).host.clone();
                host.files_dropped(&piece, paths.paths().to_vec(), cx);
            })
            .child(guard)
            .child(body)
            .into_any_element()
    }
}
