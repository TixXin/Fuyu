use gpui::{App, Entity, EntityId, Focusable, Window};

use super::{Board, Bridge, HOME, Island};

pub(super) fn press(bridge: &Bridge) -> impl Fn(&mut Window, &mut App) + use<> {
    let owner = bridge.home.borrow().as_ref().map(|home| home.board.entity_id());
    let bridge = bridge.me.clone();
    move |window, cx| {
        let (Some(bridge), Some(owner)) = (bridge.upgrade(), owner) else { return };
        let Some(board) = current(&bridge, owner, window, cx) else { return };
        board.update(cx, |board, cx| board.edit(!board.is_editing(), cx));
    }
}

fn current(bridge: &Bridge, owner: EntityId, window: &mut Window, cx: &App) -> Option<Entity<Board>> {
    if bridge.faces.borrow().previews.contains(&window.window_handle().window_id()) {
        return None;
    }
    let root = window.root::<Island>().flatten()?;
    let island = root.read(cx);
    if !island.is_open() || island.is_hidden() || island.active_page().map(|key| key.as_ref()) != Some(HOME) {
        return None;
    }
    let home = bridge.home.borrow();
    let home = home.as_ref()?;
    if home.board.entity_id() != owner || !home.seen || !home.save.ready() {
        return None;
    }
    home.board.read(cx).focus_handle(cx).is_rendered(window).then(|| home.board.clone())
}

#[cfg(test)]
mod tests;
