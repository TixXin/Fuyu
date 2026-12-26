use app_kit::{Size, Theme};
use gpui::{Div, FontFallbacks, Styled, div};

#[cfg(target_os = "macos")]
const FALLBACKS: &[&str] = &["PingFang SC", "Apple Color Emoji"];
#[cfg(not(target_os = "macos"))]
const FALLBACKS: &[&str] = &["Microsoft YaHei UI", "Microsoft YaHei", "Segoe UI Emoji"];

pub fn lettered(theme: &Theme) -> Div {
    let mut made = div()
        .text_size(theme.text_size(Size::M))
        .line_height(theme.line_height(Size::M))
        .text_color(theme.colors.text);
    let style = made.text_style();
    style.font_family = Some(theme.font.clone());
    style.font_fallbacks = Some(FontFallbacks::from_fonts(
        FALLBACKS.iter().map(|name| (*name).to_owned()).collect(),
    ));
    made
}
