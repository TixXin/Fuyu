use std::{rc::Rc, sync::Arc};

use gpui::{App, Div, ElementId, IntoElement, InteractiveElement, ObjectFit, ParentElement, Rems, RenderImage, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, StyledImage, TimedTransformation, Transformation, Window, canvas, div, img, prelude::FluentBuilder, svg};

use crate::{assets::{has_icon, icon_path}, badge::{Badge, BadgeKind}, image::{Fit, Got, Seen, Wanted, paint, picture}, theme::{Paint, Radius, Size, Theme, legible, hex}};

const UNKNOWN: &str = "square-dashed";
const LOST: &str = "image-off";
const SPIN_FPS: f32 = 30.0;
const CORNER: f32 = 0.6;

pub type FetchSvg = Arc<dyn Fn(&mut App) -> Option<Arc<[u8]>> + Send + Sync>;

#[derive(Clone)]
pub enum IconSource {
    Name(SharedString),
    Emoji(SharedString),
    Svg(Arc<[u8]>),
    DeferredSvg(SharedString, FetchSvg),
    Picture(Arc<RenderImage>),
    Key(SharedString),
    FileType(SharedString),
    Swatch(u32),
}

impl PartialEq for IconSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Name(one), Self::Name(two)) | (Self::Emoji(one), Self::Emoji(two)) | (Self::FileType(one), Self::FileType(two)) | (Self::Key(one), Self::Key(two)) => one == two,
            (Self::DeferredSvg(one, _), Self::DeferredSvg(two, _)) => one == two,
            (Self::Svg(one), Self::Svg(two)) => one == two,
            (Self::Picture(one), Self::Picture(two)) => Arc::ptr_eq(one, two),
            (Self::Swatch(one), Self::Swatch(two)) => one == two,
            _ => false,
        }
    }
}

impl std::fmt::Debug for IconSource {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(name) => write!(out, "Name({name})"),
            Self::Emoji(emoji) => write!(out, "Emoji({emoji})"),
            Self::DeferredSvg(key, _) => write!(out, "DeferredSvg({key})"),
            Self::Svg(bytes) => write!(out, "Svg({} bytes)", bytes.len()),
            Self::Picture(_) => write!(out, "Picture"),
            Self::Key(_) => write!(out, "Key"),
            Self::FileType(ending) => write!(out, "FileType({ending})"),
            Self::Swatch(color) => write!(out, "Swatch({color:06x})"),
        }
    }
}

impl From<&'static str> for IconSource {
    fn from(name: &'static str) -> Self {
        Self::Name(name.into())
    }
}

pub fn file_icon(ending: &str) -> &'static str {
    match ending.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "heic" | "avif" => "file-image",
        "mp4" | "mov" | "mkv" | "avi" | "webm" => "file-video",
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" => "file-audio",
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" => "file-archive",
        "xls" | "xlsx" | "csv" | "tsv" | "numbers" => "file-spreadsheet",
        "ppt" | "pptx" | "key" => "presentation",
        "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "go" | "c" | "cpp" | "h" | "java" | "swift" | "html" | "css" | "sh" | "ps1" => "file-code",
        "json" | "toml" | "yaml" | "yml" | "ini" => "file-cog",
        "txt" | "md" | "pdf" | "doc" | "docx" | "rtf" | "pages" => "file-text",
        "exe" | "msi" | "app" | "dmg" | "pkg" => "app-window",
        "" => "folder",
        _ => "file",
    }
}

fn fetched(key: &SharedString, size: Rems, window: &mut Window, cx: &mut App) -> Got {
    let seen = window.use_keyed_state((ElementId::from("icon"), key.clone()), cx, |_, cx| Seen::new(cx));
    let side = f32::from(size.to_pixels(window.rem_size())) * window.scale_factor();
    let token = Rc::clone(&seen.read(cx).token);
    picture(&Wanted::within(key.clone(), side), &token, seen.entity_id(), cx)
}

#[derive(IntoElement)]
pub struct Icon {
    source: IconSource,
    size: Size,
    paint: Option<Paint>,
    badge: Option<BadgeKind>,
    spin: bool,
    scale: f32,
    turn: f32,
    name: SharedString,
}

impl Icon {
    pub fn new(source: impl Into<IconSource>) -> Self {
        Self { source: source.into(), size: Size::M, paint: None, badge: None, spin: false, scale: 1.0, turn: 0.0, name: SharedString::default() }
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = Some(paint.into());
        self
    }

    pub fn badge(mut self, badge: BadgeKind) -> Self {
        self.badge = Some(badge);
        self
    }

    pub fn spin(mut self, spin: bool) -> Self {
        self.spin = spin;
        self
    }

    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    pub fn turn(mut self, turn: f32) -> Self {
        self.turn = turn;
        self
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    fn drawing(&self, theme: &Theme, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
        let size = theme.icon_size(self.size);
        let color = self.paint.map_or_else(|| window.text_style().color, |paint| theme.paint(paint));
        let spin = self.spin && !cx.reduce_motion() && crate::theme::lively(cx);
        let line = |shape: gpui::Svg| {
            let shape = shape.size(size).flex_none().text_color(color);
            if spin {
                shape.with_timed_transformation(TimedTransformation::rotation(theme.motion.spin, Transformation::default()).with_max_fps(SPIN_FPS)).into_any_element()
            } else if (self.scale - 1.0).abs() > f32::EPSILON || self.turn.abs() > f32::EPSILON {
                let made = Transformation::scale(gpui::size(self.scale, self.scale)).with_rotation(gpui::percentage(self.turn.rem_euclid(1.0)));
                shape.with_transformation(made).into_any_element()
            } else {
                shape.into_any_element()
            }
        };
        match &self.source {
            IconSource::Name(name) => line(svg().path(icon_path(if has_icon(name) { name } else { UNKNOWN }))),
            IconSource::FileType(ending) => line(svg().path(icon_path(file_icon(ending)))),
            IconSource::Svg(bytes) => line(svg().data(bytes)),
            IconSource::DeferredSvg(_, fetch) => match fetch(cx) {
                Some(bytes) => line(svg().data(&bytes)),
                None => div().size(size).flex_none().into_any_element(),
            },
            IconSource::Emoji(emoji) => div().size(size).flex_none().flex().items_center().justify_center().text_size(size * 0.86).line_height(size).child(emoji.clone()).into_any_element(),
            IconSource::Picture(picture) => img(Arc::clone(picture)).size(size).flex_none().object_fit(ObjectFit::Contain).into_any_element(),
            IconSource::Key(key) => match fetched(key, size, window, cx) {
                Got::Failed(_) => line(svg().path(icon_path(LOST))),
                Got::Coming => div().size(size).flex_none().into_any_element(),
                Got::Here(shown) => {
                    let corner = (theme.radius(Radius::Small) * CORNER).to_pixels(window.rem_size());
                    let drawing = canvas(|_, _, _| (), move |bounds, (), window, _| paint(bounds, &shown, 0, Fit::Contain, corner, window));
                    div().size(size).flex_none().child(drawing.size_full()).into_any_element()
                }
            },
            IconSource::Swatch(color) => {
                let color = hex(*color);
                div().size(size).flex_none().rounded(theme.radius(Radius::Small) * CORNER).bg(color).border_1().border_color(legible(color, theme.colors.surface, 1.6)).into_any_element()
            }
        }
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let drawing = self.drawing(&theme, window, cx);
        let holder: Div = div().relative().flex_none().child(drawing).when_some(self.badge, |holder, kind| {
            let place = div().absolute();
            let place = match kind {
                BadgeKind::Dot => place.top(gpui::rems(-0.125)).right(gpui::rems(-0.125)),
                _ => place.top(gpui::rems(-0.5)).left(gpui::relative(0.6)),
            };
            holder.child(place.child(Badge::new(kind).paint(crate::Tone::Danger).solid()))
        });
        if self.name.is_empty() {
            holder.into_any_element()
        } else {
            holder.id("icon").role(Role::Image).aria_label(self.name).into_any_element()
        }
    }
}

#[cfg(test)]
mod tests;
