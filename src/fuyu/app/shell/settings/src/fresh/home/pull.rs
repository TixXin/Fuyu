use app_kit::{desk_card::Pull, form::{FormMoved, Value}};
use app_shell_core::{bar::peek::{MAX_TALLER, MAX_WIDER}, bar::room::{MAX_STRIP_PERCENT, MIN_FIXED_WIDTH, MIN_STRIP_PERCENT, WidthMode}, pages::size::PanelSize, settings::IslandSettings};
use app_shell_ui::PictureSize;
use gpui::{App, Context, Window};

use super::{super::before::Before, FreshSettings, Stage, pages};
use crate::{Word, island, row};

const NARROWER: f64 = -60.0;
const WIDER: f64 = 400.0;
const WIDEST: f64 = 1920.0;
const PANEL_MAX_HEIGHT: f64 = 1200.0;
const TEN: f64 = 10.0;

pub(super) struct Pulling {
    from: IslandSettings,
    drawn: PictureSize,
    room: f64,
    draft: Option<IslandSettings>,
}

fn near(value: f64, step: f64, least: f64, most: f64) -> f64 {
    ((value / step).round() * step).clamp(least, most)
}

pub(in crate::fresh) fn is_size_field(key: &str) -> bool {
    matches!(key, "island/panel.width" | "island/panel.height" | "island/bar_width_extra"
        | "island/bar_fixed_width" | "island/bar_strip_percent" | "island/bar_height"
        | "island/peek.wider" | "island/peek.taller")
}

impl Pulling {
    fn pulled(&self, is_open: bool, wide: f64, tall: f64) -> IslandSettings {
        let mut next = self.from.clone();
        if is_open {
            let share = f64::from(self.drawn.share).max(0.01);
            let size = self.drawn.own.as_ref().and_then(|key| next.page_sizes.get_mut(key)).unwrap_or(&mut next.panel);
            let height_min = if self.drawn.own.is_none() {
                app_shell_core::settings::MIN_PANEL_HEIGHT
            } else {
                app_shell_core::pages::size::MIN_HEIGHT
            };
            let pulled = PanelSize {
                width: if wide == 0.0 { size.width } else { near(size.width + wide / share, TEN, app_shell_core::pages::size::MIN_WIDTH, WIDEST) },
                height: if tall == 0.0 { size.height } else { near(size.height + tall / share, TEN, height_min, PANEL_MAX_HEIGHT) },
            };
            *size = pulled.clamped().unwrap_or(*size);
            if self.drawn.own.is_none() {
                size.height = size.height.max(app_shell_core::settings::MIN_PANEL_HEIGHT);
            }
            return next;
        }
        let scale = self.from.collapsed_scale.max(0.01);
        if tall != 0.0 {
            next.bar_height = near(next.bar_height + tall / scale, 1.0, 30.0, 44.0);
        }
        if wide != 0.0 {
            match next.bar_mode {
                WidthMode::Auto => next.bar_width_extra = near(next.bar_width_extra + wide / scale, 2.0, NARROWER, WIDER),
                WidthMode::Fixed => next.bar_fixed_width = near(next.bar_fixed_width + wide / scale, TEN, MIN_FIXED_WIDTH, WIDEST),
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
    pub(super) fn reading(&self, page: &str) -> Option<String> {
        let pull = self.pulling.as_ref()?;
        let now = pull.draft.as_ref()?;
        let start = &pull.from;
        let (a, b, unit) = if page == pages::OPEN_PANEL {
            let size = |s: &IslandSettings| pull.drawn.own.as_ref().and_then(|id| s.page_sizes.get(id)).copied().unwrap_or(s.panel);
            let (a, b) = (size(start), size(now));
            if a.width != b.width { (a.width, b.width, "px") } else { (a.height, b.height, "px") }
        } else if start.peek.wider != now.peek.wider {
            (f64::from(start.peek.wider), f64::from(now.peek.wider), "px")
        } else if start.peek.taller != now.peek.taller {
            (f64::from(start.peek.taller), f64::from(now.peek.taller), "px")
        } else if start.bar_height != now.bar_height {
            (start.bar_height, now.bar_height, "px")
        } else {
            match now.bar_mode {
                WidthMode::Auto => (start.bar_width_extra, now.bar_width_extra, "px"),
                WidthMode::Fixed => (start.bar_fixed_width, now.bar_fixed_width, "px"),
                WidthMode::Strip => (start.bar_strip_percent, now.bar_strip_percent, "%"),
            }
        };
        (a != b).then(|| format!("{a:.0} → {b:.0} {unit}  ({:+.0})", b - a))
    }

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
                let room = (f64::from(f32::from(self.stage.desk_at.get().size.width)) - 2.0 * f64::from(app_shell_ui::SHOULDER)).max(1.0);
                self.stage.pulling = Some(Pulling { from: self.known.island.clone(), drawn, room, draft: None });
            }
            Pull::By { wide, tall } => {
                let Some(pulling) = &mut self.stage.pulling else { return };
                let (wide, tall) = (f64::from(wide), f64::from(tall));
                let next = if is_glance { pulling.pulled_glance(wide, tall) } else { pulling.pulled(is_open, wide, tall) };
                if pulling.draft.as_ref().unwrap_or(&pulling.from) == &next {
                    return;
                }
                pulling.draft = Some(next);
                self.stage.try_size(self.stage.pulling.as_ref().and_then(|pull| pull.draft.as_ref()), cx);
                cx.notify();
            }
            Pull::Done => {
                let Some(Pulling { from, draft: Some(same), .. }) = self.stage.pulling.take() else { return };
                self.commit_size(from, same, window, cx);
            }
            Pull::Cancel => {
                self.stage.drop_pull(cx);
                cx.notify();
            }
        }
    }

    pub(super) fn commit_size(&mut self, from: IslandSettings, same: IslandSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_preview(from, same, Word::TabSize, window, cx);
    }

    pub(in crate::fresh) fn commit_preview(&mut self, from: IslandSettings, same: IslandSettings, what: Word, window: &mut Window, cx: &mut Context<Self>) {
        if same == from {
            self.stage.settle_size(cx);
            self.fill(window, cx);
            cx.notify();
            return;
        }
        let write = self.known.keep_preview(from.clone(), same.clone());
        self.tell(write, window, cx);
        self.turn_stage(window, cx);
        self.remember_as("island/preview".into(), what.shared(app_kit::Theme::of(cx).lang),
            Some(Before::Preview(Box::new((from, same)))), crate::fresh::topics::Stage::Writing(self.changes), cx);
        self.reload(cx);
    }

    pub(in crate::fresh) fn note_size_typed(&mut self, event: &app_kit::form::FormTyped) {
        if !is_size_field(&event.key) {
            return;
        }
        match &event.value {
            Some(value @ Value::Number(_)) => {
                self.stage.size_typed.insert(event.key.clone(), value.clone());
            }
            _ => {
                self.stage.size_typed.remove(&event.key);
            }
        }
    }

    fn apply_size_typed(&mut self) -> Option<(IslandSettings, IslandSettings)> {
        if self.stage.size_typed.is_empty() {
            return None;
        }
        let from = self.known.island.clone();
        let mut next = from.clone();
        let mut changed = false;
        for (key, value) in std::mem::take(&mut self.stage.size_typed) {
            changed |= island::store(&mut next, &self.known.facts, &key, &value);
        }
        (changed && next != from).then_some((from, next))
    }

    pub(in crate::fresh) fn send_size_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((from, next)) = self.apply_size_typed() {
            self.commit_size(from, next, window, cx);
        }
    }

    pub(in crate::fresh) fn take_size_rest(&mut self) -> Option<crate::writes::Write> {
        let (from, next) = self.apply_size_typed()?;
        Some(self.known.keep_preview(from, next))
    }

    pub(in crate::fresh) fn size_input(&mut self, event: &app_kit::form::FormEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let app_kit::form::FormEvent::Change { key, value: value @ Value::Number(_) } = event else { return false };
        if !is_size_field(key.as_ref()) {
            return false;
        }
        self.stage.size_typed.remove(key);
        let from = self.known.island.clone();
        let mut next = from.clone();
        if island::store(&mut next, &self.known.facts, key, value) {
            self.commit_size(from, next, window, cx);
        } else {
            self.say_problem(Word::NotSaved, "", cx);
        }
        true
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
        let mut pulling = Pulling { from: from.clone(), drawn: drawn.clone(), room: 800.0, draft: None };
        let next = pulling.pulled(true, 50.0, 0.0);
        assert_eq!(next.panel.width, from.panel.width + 100.0);
        assert_eq!(next.panel.height, from.panel.height);
        assert_eq!(pulling.pulled(false, 0.0, 99.0).bar_height, 44.0);
        from.page_sizes.insert("a#b".into(), from.panel);
        pulling = Pulling { from: from.clone(), drawn: PictureSize { own: Some("a#b".into()), ..drawn }, room: 800.0, draft: None };
        let next = pulling.pulled(true, 50.0, 0.0);
        assert_eq!(next.panel, from.panel);
        assert_eq!(next.page_sizes["a#b"].width, from.panel.width + 100.0);
    }

    #[test]
    fn collapsed_drag_scales_down_and_expanded_drag_caps_at_form_limits() {
        let mut from = IslandSettings { collapsed_scale: 1.5, bar_mode: WidthMode::Fixed, bar_fixed_width: 300.0, ..IslandSettings::default() };
        let drawn = PictureSize { width: 800.0, height: 320.0, share: 1.0, own: None };
        let pulling = Pulling { from: from.clone(), drawn: drawn.clone(), room: 800.0, draft: None };
        let scaled = pulling.pulled(false, 30.0, 6.0);
        assert_eq!(scaled.bar_fixed_width, 320.0);
        assert_eq!(scaled.bar_height, from.bar_height + 4.0);
        from.bar_mode = WidthMode::Strip;
        from.bar_strip_percent = 60.0;
        let strip = Pulling { from, drawn: drawn.clone(), room: 800.0, draft: None }.pulled(false, 80.0, 0.0);
        assert_eq!(strip.bar_strip_percent, 70.0);
        let capped = Pulling { from: IslandSettings::default(), drawn, room: 800.0, draft: None }.pulled(true, 5000.0, 5000.0);
        assert_eq!(capped.panel.width, WIDEST);
        assert_eq!(capped.panel.height, PANEL_MAX_HEIGHT);
    }
}
