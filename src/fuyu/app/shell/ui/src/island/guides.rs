use app_kit::{Lang, Size, Theme, Tween, unit};
use app_shell_core::{
    pages::size::PanelSize,
    place::{
        Edge,
        resize::{Detent, Guide, Preset, PresetSize, Stop, detent_guides, height_detents, panel_presets, preset_guides, width_detents},
    },
};
use app_shell_native::Outline;
use app_kit::corner::turn;
use gpui::{
    AnyElement, Bounds, Context, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Role, SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div,
    point, px, size,
};

use super::{Face, Island};
use crate::words::Word;

const LINE: f32 = 1.5;
const DASHES: [f32; 2] = [5.0, 4.0];
const DASHED: f32 = 0.95;

pub(super) struct Pulled<'a> {
    pub key: &'a str,
    pub usual: PanelSize,
    pub wide: bool,
    pub tall: bool,
    pub corner: bool,
    pub from_above: bool,
    pub wall: Option<Edge>,
}

pub(super) struct Note {
    pub words: SharedString,
    pub shown: Tween,
    _goes: Option<Task<()>>,
}

#[derive(Default)]
struct Guides {
    widths: Vec<Guide<Detent>>,
    heights: Vec<Guide<Detent>>,
    presets: Vec<Guide<Preset>>,
}

struct Mark {
    area: Bounds<Pixels>,
    shape: Shape,
    strength: f32,
    on: bool,
}

#[derive(Clone, Copy)]
enum Shape {
    Sides { left: bool, right: bool },
    Level { above: bool },
    Whole,
}

fn stop_name(stop: Stop) -> Option<Word> {
    Some(match stop {
        Stop::Least => Word::LeastSize,
        Stop::Compact => Word::MediumSize,
        Stop::Usual => Word::NormalSize,
        Stop::Wide => Word::WideSize,
        Stop::Tall => Word::TallSize,
        Stop::Most => Word::MaxSize,
        Stop::Wider | Stop::Widest => return None,
    })
}

fn preset_name(preset: PresetSize) -> Word {
    match preset {
        PresetSize::Compact => Word::CompactSize,
        PresetSize::Usual => Word::NormalSize,
        PresetSize::Large => Word::LargeSize,
    }
}

fn landed<T: Copy>(guides: &[Guide<T>]) -> Option<T> {
    guides.iter().find(|guide| guide.on).map(|guide| guide.of)
}

impl Guides {
    fn name(&self, pulled: &Pulled<'_>, lang: Lang) -> Option<SharedString> {
        if let Some(preset) = landed(&self.presets) {
            return Some(preset_name(preset.size).shared(lang));
        }
        let name = |guides| landed(guides).and_then(|detent: Detent| stop_name(detent.stop)).map(|word| word.shared(lang));
        match (pulled.wide, pulled.tall) {
            (true, false) => name(&self.widths),
            (false, true) => name(&self.heights),
            _ => {
                let (width, height) = (name(&self.widths)?, name(&self.heights)?);
                Some(if width == height { width } else { format!("{width} · {height}").into() })
            }
        }
    }
}

impl Island {
    fn size_now(&self) -> PanelSize {
        let (panel, scale) = (self.panel_size(), self.settings.expanded_scale);
        PanelSize { width: (panel.width / scale).round(), height: (panel.height / scale).round() }
    }

    fn guides(&self, pulled: &Pulled<'_>) -> Guides {
        let (w, h) = self.limits(pulled.key);
        let (now, usual) = (self.size_now(), pulled.usual);
        let mut widths = if pulled.wide { detent_guides(now.width, &width_detents(usual.width, w)) } else { Vec::new() };
        let mut heights = if pulled.tall { detent_guides(now.height, &height_detents(usual.height, h)) } else { Vec::new() };
        if !pulled.corner {
            return Guides { widths, heights, presets: Vec::new() };
        }
        let presets = preset_guides(now.width, now.height, &panel_presets((usual.width, usual.height), w, h));
        let whole = landed(&presets).is_some();
        widths.retain(|guide| guide.on && !whole);
        heights.retain(|guide| guide.on && !whole);
        Guides { widths, heights, presets }
    }

    pub(super) fn is_on_guide(&self, lang: Lang) -> bool {
        self.pulled().is_some_and(|pulled| self.guides(&pulled).name(&pulled, lang).is_some())
    }

    pub(super) fn size_words(&self, pulled: &Pulled<'_>, lang: Lang) -> SharedString {
        let now = self.size_now();
        let size = format!("{} × {}", now.width, now.height);
        match self.guides(pulled).name(pulled, lang) {
            Some(name) => format!("{size} · {name}").into(),
            None => size.into(),
        }
    }

    pub(super) fn size_guides(&self, theme: &Theme, shape: Outline) -> Option<AnyElement> {
        let pulled = self.pulled()?;
        let guides = self.guides(&pulled);
        let (now, scale) = (self.size_now(), self.settings.expanded_scale);
        let area = |width: f64, height: f64| {
            let (width, height) = ((width * scale) as f32, (height * scale) as f32);
            let left = match pulled.wall {
                Some(Edge::Left) => shape.left,
                Some(Edge::Right) => shape.left + shape.width - width,
                _ => shape.left + (shape.width - width) / 2.0,
            };
            let top = match (pulled.wall, pulled.from_above) {
                (Some(_), _) => shape.top + (shape.height - height) / 2.0,
                (None, true) => shape.top + shape.height - height,
                (None, false) => shape.top,
            };
            Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
        };
        let sides = Shape::Sides { left: pulled.wall != Some(Edge::Left), right: pulled.wall != Some(Edge::Right) };
        let mark = |area, shape, strength: f64, on| Mark { area, shape, strength: strength as f32, on };
        let widths = guides.widths.iter().map(|guide| mark(area(guide.of.at, now.height), sides, guide.strength, guide.on));
        let heights = guides.heights.iter().map(|guide| {
            mark(area(now.width, guide.of.at), Shape::Level { above: pulled.from_above }, guide.strength, guide.on)
        });
        let presets = guides.presets.iter().map(|guide| {
            mark(area(guide.of.width, guide.of.height), Shape::Whole, guide.strength, guide.on)
        });
        let marks: Vec<_> = widths.chain(heights).chain(presets).collect();
        let accent = theme.colors.accent;
        let drawn = canvas(|_, _, _| (), move |_, (), window, _| {
            for mark in &marks {
                mark.paint(shape, accent, window);
            }
        });
        Some(drawn.absolute().size_full().into_any_element())
    }

    pub(super) fn note_size(&mut self, pulled: Option<Pulled<'_>>, done: bool, cx: &mut Context<Self>) {
        let Some(pulled) = pulled else { return };
        let words = self.size_words(&pulled, Self::theme(cx).lang);
        self.note_words(words, done, cx);
    }

    pub(super) fn note_words(&mut self, words: SharedString, done: bool, cx: &mut Context<Self>) {
        let theme = Self::theme(cx);
        let still = self.stands_still(cx);
        let mut shown = self.resize.note.take().map_or_else(|| Tween::new(0.0), |note| note.shown);
        if still {
            shown = Tween::new(1.0);
        } else {
            shown.aim(1.0, cx);
        }
        let goes = done.then(|| {
            let stay = cx.background_executor().timer(theme.motion.quiet);
            cx.spawn(async move |island, cx| {
                stay.await;
                drop(island.update(cx, |island, cx| {
                    let still = island.stands_still(cx);
                    if still {
                        island.resize.note = None;
                    } else if let Some(note) = &mut island.resize.note {
                        note.shown.aim(0.0, cx);
                    }
                    cx.notify();
                }));
            })
        });
        self.resize.note = Some(Note { words, shown, _goes: goes });
        cx.notify();
    }

    pub(super) fn size_note(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let note = self.resize.note.as_ref().filter(|_| self.face == Face::Panel && self.is_open())?;
        let shown = note.shown.now(window, cx);
        (shown > 0.0).then(|| badge(note.words.clone(), shown, theme))
    }
}

impl Mark {
    fn paint(&self, island: Outline, accent: Hsla, window: &mut Window) {
        let (left, right) = (self.area.left(), self.area.right());
        let (top, bottom) = (self.area.top(), self.area.bottom());
        let most = self.area.size.width.min(self.area.size.height) / 2.0;
        let [top_left, top_right, bottom_right, bottom_left] = island.radii.map(|radius| px(radius).min(most));
        let color = accent.opacity(if self.on { 1.0 } else { DASHED * self.strength });
        let line = |draw: &dyn Fn(&mut PathBuilder), window: &mut Window| {
            let mut path = PathBuilder::stroke(px(LINE));
            if !self.on {
                path = path.dash_array(&DASHES.map(px));
            }
            draw(&mut path);
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        match self.shape {
            Shape::Sides { left: on_left, right: on_right } => {
                for (shown, x, above, below) in [(on_left, left, top_left, bottom_left), (on_right, right, top_right, bottom_right)] {
                    if shown {
                        line(&|path| {
                            path.move_to(point(x, top + above));
                            path.line_to(point(x, bottom - below));
                        }, window);
                    }
                }
            }
            Shape::Level { above: at_top } => {
                let (y, near, far) = if at_top { (top, top_left, top_right) } else { (bottom, bottom_left, bottom_right) };
                line(&|path| {
                    path.move_to(point(left + near, y));
                    path.line_to(point(right - far, y));
                }, window);
            }
            Shape::Whole => line(&|path| {
                path.move_to(point(left, top + top_left));
                path.line_to(point(left, bottom - bottom_left));
                turn(path, point(left, bottom - bottom_left), point(left, bottom), point(left + bottom_left, bottom), island.exponent);
                path.line_to(point(right - bottom_right, bottom));
                turn(path, point(right - bottom_right, bottom), point(right, bottom), point(right, bottom - bottom_right), island.exponent);
                path.line_to(point(right, top + top_right));
                if !island.flush {
                    turn(path, point(right, top + top_right), point(right, top), point(right - top_right, top), island.exponent);
                    path.line_to(point(left + top_left, top));
                    turn(path, point(left + top_left, top), point(left, top), point(left, top + top_left), island.exponent);
                }
            }, window),
        }
    }
}

fn badge(words: SharedString, shown: f32, theme: &Theme) -> AnyElement {
    let label = label(words, theme);
    div().absolute().left_0().bottom(unit(16.0)).w_full().flex().justify_center().opacity(shown).child(label).into_any_element()
}

pub(super) fn label(words: SharedString, theme: &Theme) -> impl IntoElement {
    div()
        .id("size-note")
        .role(Role::Status)
        .aria_label(words.clone())
        .h(unit(26.0))
        .px(theme.space(Size::M))
        .flex()
        .items_center()
        .rounded_full()
        .bg(theme.colors.popup)
        .border_1()
        .border_color(theme.colors.line)
        .text_size(theme.text_size(Size::S))
        .text_color(theme.colors.text)
        .child(words)
}
