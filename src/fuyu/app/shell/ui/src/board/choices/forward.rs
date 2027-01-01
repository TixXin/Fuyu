use gpui::{Context, Window};

use super::{Board, HomeSettingsVisit, Source, super::WidgetKind};

pub(super) fn settings(
    id: String,
    kind: &WidgetKind,
    source: Source,
    window: &Window,
    cx: &mut Context<Board>,
) {
    let visit = HomeSettingsVisit::new(cx.weak_entity(), window.window_handle(), id, kind, source);
    cx.defer(move |cx| {
        if let Some(host) = visit.current_host(cx) {
            host.widget_settings(visit, cx);
        }
    });
}
