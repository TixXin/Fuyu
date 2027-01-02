include!("visibility.rs");

use gpui::{KeyContext, ParentElement, SharedString, div};

const CARD: &str = "FuyuBoardCard";

#[derive(Clone)]
pub(super) struct Target {
    card: Rc<Selection>,
    pub(super) key: SharedString,
    bounds: Rect,
    editing: bool,
}

impl Target {
    pub(super) fn id(&self) -> &str {
        &self.card.id
    }

    pub(super) fn index(&self) -> usize {
        self.card.index
    }

    pub(super) fn context(&self) -> KeyContext {
        let mut context = KeyContext::default();
        context.set(CARD, self.key.clone());
        context
    }

    pub(super) fn place(&self, board: &Board) -> Rect {
        Bounds::new(board.origin + self.bounds.origin, self.bounds.size)
    }

    fn same_source(&self, board: &Board) -> bool {
        board.layout.item(self.id()).is_some_and(|item| {
            item.plugin == self.card.plugin && item.widget == self.card.widget
        })
    }

    pub(super) fn current(&self, board: &Board) -> bool {
        let card = &self.card;
        board.is_shown
            && !board.is_picture()
            && board.is_editing == self.editing
            && board.turned == card.turn
            && board.page == card.page
            && board.hand.carried().is_none()
            && board.layout.items.get(card.index).is_some_and(|item| {
                item.id == card.id && item.size == card.size
            })
            && self.same_source(board)
            && board.plan().page_of(card.index) == board.page
    }
}

#[derive(Clone, Default)]
pub(super) struct Cards(Rc<[Target]>);

impl Cards {
    pub(super) fn measure(&self, page: Div) -> Div {
        if let [target] = self.0.as_ref() {
            return target.card.measure(page);
        }
        let cards = self.clone();
        page.on_children_prepainted(move |rows, _, _| {
            for target in cards.0.iter() {
                target.card.rows.set(rows.clone());
            }
        })
    }

    pub(super) fn finish(&self, share: f32) -> impl IntoElement + use<> {
        div()
            .absolute()
            .size_full()
            .children(self.0.iter().map(|target| target.card.finish(share)))
    }
}

impl Board {
    pub(super) fn track_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_editing || self.is_picture() || !self.is_shown {
            self.track_visibility(window, cx);
            return;
        }
        if self.visibility.as_ref().is_some_and(|v| v.window == window.window_handle()) {
            return;
        }
        let display = cx.observe_window_display(window, |board, window, cx| {
            board.await_paint(window, cx);
            cx.notify();
        });
        let shown = cx.observe_window_visibility(window, |board, _, window, cx| {
            board.await_paint(window, cx);
            cx.notify();
        });
        self.visibility = Some(Visibility {
            window: window.window_handle(),
            last: None,
            pending: Rc::default(),
            _display: display,
            _shown: shown,
        });
        self.await_paint(window, cx);
    }

    pub(super) fn watch_cards(
        &mut self,
        scene: &Scene,
        theme: &Theme,
        window: &Window,
        cx: &App,
    ) -> Option<Cards> {
        if let Some(id) = &self.at {
            let focused = if self.focus.is_focused(window) {
                self.menu_target(id)
            } else {
                self.focused_card(window, cx)
            };
            if focused.is_some_and(|target| !target.same_source(self)) {
                self.at = None;
            }
        }
        let selected = self.watch_selection(scene, theme, window, cx);
        if self.visibility.is_none() || scene.float.is_some() || scene.cells.is_empty() {
            self.painted = Cards::default();
            return None;
        }
        let cards = scene.cells.iter().enumerate().filter_map(|(row, cell)| {
            let item = &scene.layout.items[cell.index];
            let spot = *self.spots.get(&item.id)?;
            let selected = selected.as_ref().filter(|watch| watch.row == row);
            let card = selected.cloned().unwrap_or_else(|| {
                Rc::new(Selection {
                    viewport: window.fully_visible_bounds(),
                    scale: window.scale_factor(),
                    font_scale: theme.font_scale,
                    room: self.board_room(),
                    page: self.page,
                    turn: self.turned,
                    down: self.down,
                    index: cell.index,
                    id: item.id.clone(),
                    plugin: item.plugin.clone(),
                    widget: item.widget.clone(),
                    size: item.size,
                    spot,
                    face: false,
                    row,
                    rows: Cell::default(),
                    painted: Cell::default(),
                })
            });
            let key = format!(
                "cell-{}:{}{}:{}{}",
                item.id.len(), item.id, item.plugin.len(), item.plugin, item.widget,
            );
            Some(Target {
                card,
                key: key.into(),
                bounds: Bounds::new(
                    point(px(cell.left as f32), px(cell.top as f32)),
                    size(px(cell.width as f32), px(cell.height as f32)),
                ),
                editing: self.is_editing,
            })
        });
        self.painted = Cards(cards.collect());
        Some(self.painted.clone())
    }

    pub(super) fn menu_target(&self, id: &str) -> Option<Target> {
        self.painted.0.iter().find(|target| target.id() == id).cloned()
    }

    pub(super) fn focused_card(&self, window: &Window, cx: &App) -> Option<Target> {
        if !self.focus.contains_focused(window, cx) || self.focus.is_focused(window) {
            return None;
        }
        let stack = window.context_stack();
        let mut cards = stack.iter().filter_map(|context| context.get(CARD));
        let key = cards.next()?;
        if cards.next().is_some() {
            return None;
        }
        self.painted.0.iter().find(|target| target.key == *key).cloned()
    }

    pub(super) fn card_visible(&mut self, index: usize, window: &Window, cx: &App) -> bool {
        let Some(target) = self.painted.0.iter().find(|target| target.index() == index) else {
            return false;
        };
        let Some(visibility) = &mut self.visibility else { return false };
        let previous = visibility.last.replace(target.card.clone());
        let visible = self.selection_visible(&self.plan(), index, window, cx);
        if let Some(visibility) = &mut self.visibility {
            visibility.last = previous;
        }
        visible
    }
}
