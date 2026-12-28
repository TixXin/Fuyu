use app_kit::{desk_card::Pull, form::{FormMoved, Value}};
use app_shell_core::{bar::peek::{MAX_TALLER, MAX_WIDER}, bar::room::{MAX_STRIP_PERCENT, MIN_FIXED_WIDTH, MIN_STRIP_PERCENT, WidthMode}, pages::size::PanelSize, settings::IslandSettings};
use app_shell_ui::PictureSize;
use gpui::{App, Context, Window};

use super::{super::before::Before, FreshSettings, Stage, pages};
use crate::{Word, island, row};

const NARROWER: f64 = -60.0;
const WIDER: f64 = 400.0;
const WIDEST: f64 = 1920.0;
const TEN: f64 = 10.0;

pub(super) struct Pulling {
    from: IslandSettings,
    drawn: PictureSize,
    room: f64,
    moved: bool,
}

fn near(value: f64, step: f64, least: f64, most: f64) -> f64 {
    ((value / step).round() * step).clamp(least, most)
}

impl Pulling {
    fn pulled(&self, is_open: bool, wide: f64, tall: f64) -> IslandSettings {
        let mut next = self.from.clone();
        if is_open {
            let share = f64::from(self.drawn.share).max(0.01);
            let size = self.drawn.own.as_ref().and_then(|key| next.page_sizes.get_mut(key)).unwrap_or(&mut next.panel);
            let pulled = PanelSize {
                width: if wide == 0.0 { size.width } else { near(size.width + wide / share, TEN, 0.0, f64::MAX) },
                height: if tall == 0.0 { size.height } else { near(size.height + tall / share, TEN, 0.0, f64::MAX) },
            };
            *size = pulled.clamped().unwrap_or(*size);
            return next;
        }
        if tall != 0.0 {
            next.bar_height = near(next.bar_height + tall, 1.0, 30.0, 44.0);
        }
        if wide != 0.0 {
            match next.bar_mode {
                WidthMode::Auto => next.bar_width_extra = near(next.bar_width_extra + wide, 2.0, NARROWER, WIDER),
                WidthMode::Fixed => next.bar_fixed_width = near(next.bar_fixed_width + wide, TEN, MIN_FIXED_WIDTH, WIDEST),
                WidthMode::Strip => next.bar_strip_percent = near(next.bar_strip_percent + wide / self.room.max(1.0) * 100.0, 1.0, MIN_STRIP_PERCENT, MAX_STRIP_PERCENT),
            }
        }
        next
    }

    fn pulled_glance(&self, wide: f64, tall: f64) -> IslandSettings {
        let mut next = self.from.clone();
        let grown = |from: u16, by: f64, step: f64, most: u16| near(f64::from(from) + by, step, 0.0, f64::from(most)) as u16;
        if wide != 0.0 {
            next.peek.wider = grown(next.peek.wider, wide, TEN, MAX_WIDER);
        }
        if tall != 0.0 {
            next.peek.taller = grown(next.peek.taller, tall, 2.0, MAX_TALLER);
        }
        next
    }
}

impl Stage {
    fn try_size(&self, size: Option<&IslandSettings>, cx: &mut App) {
        if let Some(island) = &self.island {
            island.update(cx, |island, cx| island.try_picture_size(size, cx));
        }
    }

    pub(in crate::fresh) fn settle_size(&self, cx: &mut App) {
        if self.pulling.is_none() {
            self.try_size(None, cx);
            self.try_corner(None, cx);
        }
    }

    pub(in crate::fresh) fn drop_pull(&mut self, cx: &mut App) {
        self.pulling = None;
        self.settle_size(cx);
    }
}

impl FreshSettings {
    pub(super) fn pull(&mut self, pull: Pull, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.at == pages::OPEN_PANEL;
        let is_glance = self.at == pages::GLANCE_SIZE;
        match pull {
            Pull::Start => {
                let Some(island) = &self.stage.island else { return };
                let drawn = island.read(cx).picture_size();
                let room = f64::from(f32::from(self.stage.desk_at.get().size.width));
                self.stage.pulling = Some(Pulling { from: self.known.island.clone(), drawn, room, moved: false });
            }
            Pull::By { wide, tall } => {
                let Some(pulling) = &mut self.stage.pulling else { return };
                let (wide, tall) = (f64::from(wide), f64::from(tall));
                let next = if is_glance { pulling.pulled_glance(wide, tall) } else { pulling.pulled(is_open, wide, tall) };
                pulling.moved = true;
                app_shell_ui::wear_size(&mut self.known.island, &next);
                self.stage.try_size(Some(&next), cx);
                self.fill(window, cx);
                cx.notify();
            }
            Pull::Done => {
                let Some(Pulling { from, moved, .. }) = self.stage.pulling.take() else { return };
                let mut same = from.clone();
                app_shell_ui::wear_size(&mut same, &self.known.island);
                if !moved || same == from {
                    self.stage.settle_size(cx);
                    return;
                }
                let write = self.known.keep_size(same);
                self.tell(write, window, cx);
                self.remember("island/size".into(), Word::TabSize.shared(app_kit::Theme::of(cx).lang), Some(Before::Size(Box::new(from))), cx);
                self.reload(cx);
            }
            Pull::Cancel => {
                let Some(Pulling { from, .. }) = self.stage.pulling.take() else { return };
                app_shell_ui::wear_size(&mut self.known.island, &from);
                self.stage.settle_size(cx);
                self.fill(window, cx);
                cx.notify();
            }
        }
    }

    pub(in crate::fresh) fn size_moved(&mut self, event: &FormMoved, cx: &mut Context<Self>) {
        if !event.key.starts_with(row::PREFIX) {
            return;
        }
        let mut next = self.known.island.clone();
        if island::store(&mut next, &self.known.facts, &event.key, &Value::Number(event.value)) {
            self.stage.try_size(Some(&next), cx);
            self.stage.try_corner(Some(&next), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_changes_the_size_that_is_drawn() {
        let mut from = IslandSettings::default();
        let drawn = PictureSize { width: 800.0, height: 320.0, share: 0.5, own: None };
        let mut pulling = Pulling { from: from.clone(), drawn: drawn.clone(), room: 800.0, moved: false };
        let next = pulling.pulled(true, 50.0, 0.0);
        assert_eq!(next.panel.width, from.panel.width + 100.0);
        assert_eq!(next.panel.height, from.panel.height);
        assert_eq!(pulling.pulled(false, 0.0, 99.0).bar_height, 44.0);
        from.page_sizes.insert("a#b".into(), from.panel);
        pulling = Pulling { from: from.clone(), drawn: PictureSize { own: Some("a#b".into()), ..drawn }, room: 800.0, moved: false };
        let next = pulling.pulled(true, 50.0, 0.0);
        assert_eq!(next.panel, from.panel);
        assert_eq!(next.page_sizes["a#b"].width, from.panel.width + 100.0);
    }
}
