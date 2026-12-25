use gpui::App;

pub fn hold_while_pasting<Hold: 'static>(take: impl Fn() -> Option<Hold> + 'static, cx: &mut App) {
    cx.intercept_keystrokes(move |event, _, cx| {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.secondary(cx)
            && keystroke.key == "v"
            && let Some(hold) = take()
        {
            cx.defer(move |_| drop(hold));
        }
    })
    .detach();
}
