use super::screens::Screen;
use super::state::Stage;

pub const MIN_NOTCH_WING: f64 = 56.0;
pub const TUCKED_NOTCH_INSET: f64 = 2.0;
pub const NOTCH_DROP_HEIGHT: f64 = 38.0;
pub const MAX_NOTCH_RING_EXTRA: f64 = 12.0;

pub(crate) const SIMULATED_NOTCH_TUCKED_VISIBLE: f64 = 6.0;

const SIMULATED_NOTCH_WIDTH: f64 = 240.0;
const SIMULATED_NOTCH_HEIGHT: f64 = 32.0;
const SIMULATED_NOTCH_GAP_SHARE: f64 = 0.3;
pub(crate) const NOTCH_BOTTOM_RADIUS: f64 = 14.0;
const TUCKED_NOTCH_BOTTOM_RADIUS: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    pub width: f64,
    pub height: f64,
    pub simulated: bool,
}

impl Notch {
    pub const fn real(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            simulated: false,
        }
    }

    pub fn simulated(collapsed_scale: f64) -> Self {
        Self {
            width: SIMULATED_NOTCH_WIDTH * SIMULATED_NOTCH_GAP_SHARE * collapsed_scale,
            height: SIMULATED_NOTCH_HEIGHT * collapsed_scale,
            simulated: true,
        }
    }

    pub(crate) fn slides_to_tuck(self) -> bool {
        self.simulated
    }

    pub(crate) fn tucked_depth(self) -> f64 {
        (self.height - SIMULATED_NOTCH_TUCKED_VISIBLE).max(0.0)
    }

    pub fn tucked_size(self) -> (f64, f64) {
        ((self.width - 2.0 * TUCKED_NOTCH_INSET).max(1.0), self.height)
    }

    pub fn bottom_radius(self, tucked: bool) -> f64 {
        if tucked && !self.simulated {
            TUCKED_NOTCH_BOTTOM_RADIUS
        } else {
            NOTCH_BOTTOM_RADIUS
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoForm {
    Notch,
    Top,
}

pub fn wants_notch(stage: &Stage) -> bool {
    stage.fit_notch
        && !stage.under_menu_bar
        && stage.placed_position().is_none()
        && stage.margin_y <= 0.0
        && stage.side().is_none()
}

pub fn has_stale_notch(stage: &Stage) -> bool {
    stage.notch.is_some() && !wants_notch(stage)
}

pub fn notch_ring_extra(extra: Option<f64>) -> f64 {
    extra
        .filter(|value| value.is_finite())
        .map_or(0.0, |value| value.clamp(0.0, MAX_NOTCH_RING_EXTRA))
}

pub(crate) fn collapsed_size(stage: &Stage, notch: Notch) -> (f64, f64) {
    let scale = stage.collapsed_scale.max(0.01);
    let mut height = notch.height / scale;
    if stage.tucked && !notch.simulated {
        return (
            ((notch.width - 2.0 * TUCKED_NOTCH_INSET) / scale).max(1.0),
            height,
        );
    }
    if !stage.tucked && !notch.simulated {
        height += stage.notch_ring_extra;
    }
    if !stage.tucked && stage.notch_drop {
        height += NOTCH_DROP_HEIGHT;
    }
    (
        stage
            .collapsed_width
            .max(notch.width / scale + 2.0 * MIN_NOTCH_WING),
        height,
    )
}

pub(crate) fn resolve_auto_form(stage: &Stage, screen_has_notch: bool) -> Stage {
    match (stage.auto_form, screen_has_notch) {
        (false, _) => *stage,
        (true, true) => Stage {
            fit_notch: true,
            under_menu_bar: false,
            margin_y: 0.0,
            ..*stage
        },
        (true, false) => Stage {
            fit_notch: false,
            ..*stage
        },
    }
}

pub(crate) fn shown_auto_form(resolved: &Stage) -> Option<AutoForm> {
    resolved.auto_form.then_some(if resolved.fit_notch {
        AutoForm::Notch
    } else {
        AutoForm::Top
    })
}

pub(crate) fn notch_shown(resolved: &Stage, screen: &Screen) -> Option<Notch> {
    wants_notch(resolved).then(|| {
        screen
            .notch
            .unwrap_or_else(|| Notch::simulated(resolved.collapsed_scale))
    })
}

pub fn under_menu_bar(stage: &Stage, screen: &Screen) -> bool {
    let resolved = resolve_auto_form(stage, screen.notch.is_some());
    resolved.under_menu_bar || (!resolved.fit_notch && screen.notch.is_some())
}
