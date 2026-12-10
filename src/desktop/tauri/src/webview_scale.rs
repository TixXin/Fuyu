use tauri::{Runtime, Webview, Window};

use crate::win32::webview_scale;

const TEXT_SCALE_PERCENT: std::ops::RangeInclusive<u32> = 100..=225;

fn usable(scale: f64) -> bool {
    scale.is_finite() && scale > 0.0
}

fn text_scale(percent: Option<u32>) -> f64 {
    percent.filter(|percent| TEXT_SCALE_PERCENT.contains(percent)).map_or(1.0, |percent| f64::from(percent) / 100.0)
}

fn apply<R: Runtime>(webview: &Webview<R>, scale: f64) {
    if !usable(scale) {
        return;
    }
    let text = text_scale(webview_scale::text_scale_percent());
    let label = webview.label().to_string();
    let result = webview.with_webview(move |platform| {
        if let Err(error) = webview_scale::pin(&platform.controller(), scale, text) {
            eprintln!("webview scale for {label}: {error}");
        }
    });
    if let Err(error) = result {
        eprintln!("webview scale: {error}");
    }
}

pub(crate) fn attach<R: Runtime>(webview: &Webview<R>) {
    match webview.window().scale_factor() {
        Ok(scale) => apply(webview, scale),
        Err(error) => eprintln!("webview scale for {}: {error}", webview.label()),
    }
}

pub(crate) fn follow<R: Runtime>(window: &Window<R>, scale: f64) {
    for webview in window.webviews() {
        apply(&webview, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::{text_scale, usable};

    #[test]
    fn only_a_real_scale_is_applied() {
        assert!(usable(1.0));
        assert!(usable(1.5));
        assert!(!usable(0.0));
        assert!(!usable(-1.0));
        assert!(!usable(f64::NAN));
        assert!(!usable(f64::INFINITY));
    }

    #[test]
    fn the_system_text_size_is_read_as_a_factor() {
        assert_eq!(text_scale(None), 1.0);
        assert_eq!(text_scale(Some(100)), 1.0);
        assert_eq!(text_scale(Some(125)), 1.25);
        assert_eq!(text_scale(Some(175)), 1.75);
        assert_eq!(text_scale(Some(225)), 2.25);
        assert_eq!(text_scale(Some(0)), 1.0);
        assert_eq!(text_scale(Some(99)), 1.0);
        assert_eq!(text_scale(Some(400)), 1.0);
    }
}
