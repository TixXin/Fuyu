use gpui::{Context, Window};

use super::{Board, BoardDeed, Source, super::WidgetKind};

pub(super) fn settings(
    id: String,
    kind: &WidgetKind,
    source: Source,
    window: &Window,
    cx: &mut Context<Board>,
) {
    let original = cx.weak_entity();
    let bound = window.window_handle();
    let plugin = kind.plugin.clone();
    let widget = kind.widget.clone();
    cx.defer(move |cx| {
        let Some(board) = original.upgrade() else { return };
        let host = cx.with_window(board.entity_id(), |window, cx| {
            let board = board.read(cx);
            if window.window_handle() != bound
                || !board.is_shown
                || board.is_picture()
                || !board.focus.is_rendered(window)
            {
                return None;
            }
            let kind = board.kind_of(&id)?;
            (kind.plugin == plugin
                && kind.widget == widget
                && kind.settings
                && source.current_for(board, &plugin, &widget))
                .then(|| board.host.clone())
        });
        if let Some(host) = host.flatten() {
            host.told(BoardDeed::Settings { id: id.into() }, cx);
        }
    });
}
