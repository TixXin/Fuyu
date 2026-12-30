use app_kit::{Size, Theme};
use app_shell_core::settings::{FadePreset, Material, PRESETS};
use gpui::{Div, Window, px};

use super::{Dress, FreshSettings, columns, pages};

pub(super) fn across(page: &str, room: f32) -> u16 {
    let wide = columns(room);
    match page {
        pages::MATERIAL => if wide >= 6 { 5 } else { wide.min(3) },
        pages::FADE => if wide >= 4 { 4 } else { 2 },
        _ => wide,
    }
}

fn row(dress: Dress, page: &str, deep: bool, wide: usize) -> Option<(usize, usize)> {
    let (at, count) = match dress {
        Dress::Colors(preset) if page == pages::COLORS => {
            if !deep { return Some((0, 1)); }
            (PRESETS.iter().position(|one| one == preset)?, PRESETS.len())
        }
        Dress::Material(material) if page == pages::MATERIAL => {
            (Material::ALL.iter().position(|one| *one == material)?, Material::ALL.len())
        }
        Dress::Fade(fade) if page == pages::FADE => {
            (FadePreset::ALL.iter().position(|one| *one == fade)?, FadePreset::ALL.len())
        }
        _ => return None,
    };
    Some((at / wide, count.div_ceil(wide)))
}

impl FreshSettings {
    pub(super) fn reveal_card(&self, group: Div, reveal: Option<Dress>, page: &str, room: f32, theme: &Theme, window: &Window) -> Div {
        let Some(dress) = reveal else { return group };
        let Some((index, rows)) = row(dress, page, pages::is_deep(&self.at), across(page, room).into()) else {
            return group;
        };
        let scroll = self.scroll.clone();
        let origin = scroll.offset();
        let gap = theme.space(Size::Xs).to_pixels(window.rem_size());
        let margin = theme.space(Size::M).to_pixels(window.rem_size());
        group.on_children_prepainted(move |bounds, window, cx| {
            let [_, wall] = bounds.as_slice() else { return };
            let step = (wall.size.height + gap) / rows as f32;
            let top = wall.top() + step * index as f32;
            let bottom = top + step - gap;
            let scroll = scroll.clone();
            window.defer(cx, move |window, _| {
                let room = scroll.bounds();
                if room.is_empty() || scroll.offset() != origin {
                    return;
                }
                let by = (room.top() - top + gap).max(px(0.0)) + (room.bottom() - bottom - margin).min(px(0.0));
                let mut offset = origin;
                offset.y = (origin.y + by).clamp(-scroll.max_offset().y.abs(), px(0.0));
                if origin != offset {
                    scroll.set_offset(offset);
                    window.refresh();
                }
            });
        })
    }
}
