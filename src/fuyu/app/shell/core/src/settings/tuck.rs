use serde::{Deserialize, Serialize};

use super::within;
use crate::{
    open::tuck::Reach,
    place::{
        TUCK_LIP_HEIGHT_RANGE, TUCK_LIP_WIDTH_RANGE, TUCKED_EDGE_HEIGHT, TUCKED_LINE_HEIGHT,
        TuckStyle, tuck_lip,
    },
};

pub const IDLE_SECONDS_RANGE: (f64, f64) = (1.0, 3_600.0);
pub const MAX_RETRACT_DELAY_MS: f64 = 3_000.0;
pub const MAX_TOUCH_DELAY_MS: f64 = 1_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Touched {
    #[default]
    Shows,
    Opens,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TuckSettings {
    pub idle_seconds: f64,
    pub waits: bool,
    pub retracts: bool,
    pub retract_delay_ms: f64,
    pub shows_messages: bool,
    pub touched: Touched,
    pub touch_delay_ms: f64,
    pub style: TuckStyle,
    pub lip_height: f64,
    pub lip_width: f64,
}

impl Default for TuckSettings {
    fn default() -> Self {
        Self {
            idle_seconds: 120.0,
            waits: true,
            retracts: true,
            retract_delay_ms: 500.0,
            shows_messages: true,
            touched: Touched::Shows,
            touch_delay_ms: 150.0,
            style: TuckStyle::Edge,
            lip_height: 0.0,
            lip_width: 0.0,
        }
    }
}

fn lip(value: f64, range: (f64, f64)) -> f64 {
    tuck_lip(value.round(), range).unwrap_or_default()
}

impl TuckSettings {
    pub(super) fn cleaned(self) -> Self {
        let usual = Self::default();
        Self {
            idle_seconds: within(
                self.idle_seconds,
                usual.idle_seconds,
                IDLE_SECONDS_RANGE.0,
                IDLE_SECONDS_RANGE.1,
            ),
            retract_delay_ms: within(
                self.retract_delay_ms,
                usual.retract_delay_ms,
                0.0,
                MAX_RETRACT_DELAY_MS,
            ),
            touch_delay_ms: within(
                self.touch_delay_ms,
                usual.touch_delay_ms,
                0.0,
                MAX_TOUCH_DELAY_MS,
            ),
            lip_height: lip(self.lip_height, TUCK_LIP_HEIGHT_RANGE),
            lip_width: lip(self.lip_width, TUCK_LIP_WIDTH_RANGE),
            ..self
        }
    }

    pub fn strip_height(&self) -> f64 {
        match self.style {
            TuckStyle::Hidden => 0.0,
            _ if self.lip_height > 0.0 => self.lip_height,
            TuckStyle::Edge => TUCKED_EDGE_HEIGHT,
            TuckStyle::Line => TUCKED_LINE_HEIGHT,
        }
    }

    pub fn strip_width(&self, bar_width: f64) -> f64 {
        if self.lip_width > 0.0 {
            self.lip_width
        } else {
            bar_width
        }
    }

    pub fn reach(&self, open_delay_ms: f64, quiet: bool) -> Reach {
        Reach {
            out_ms: self.touch_delay_ms,
            open_ms: (self.touched == Touched::Opens && !quiet).then_some(open_delay_ms),
        }
    }

    pub fn back_after_idle(&self) -> Option<f64> {
        self.retracts.then_some(self.retract_delay_ms)
    }

    pub fn waits_for(&self, busy: bool) -> bool {
        self.waits && busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lips(lip_height: f64, lip_width: f64) -> (f64, f64) {
        let settings = TuckSettings {
            lip_height,
            lip_width,
            ..TuckSettings::default()
        }
        .cleaned();
        (settings.lip_height, settings.lip_width)
    }

    #[test]
    fn a_strip_size_of_nothing_means_the_usual_and_the_rest_is_kept_within_reach() {
        for value in [0.0, -4.0, f64::NAN, f64::INFINITY] {
            assert_eq!(lips(value, value), (0.0, 0.0));
        }
        assert_eq!(lips(1.0, 20.0), (2.0, 80.0));
        assert_eq!(lips(7.4, 160.0), (7.0, 160.0));
        assert_eq!(lips(40.0, 900.0), (14.0, 340.0));
    }

    #[test]
    fn the_strip_follows_the_style_until_the_user_sets_a_size_and_hidden_shows_nothing() {
        let height = |style, lip_height| {
            TuckSettings {
                style,
                lip_height,
                ..TuckSettings::default()
            }
            .strip_height()
        };
        assert_eq!(height(TuckStyle::Edge, 0.0), 10.0);
        assert_eq!(height(TuckStyle::Line, 0.0), 4.0);
        assert_eq!(height(TuckStyle::Line, 9.0), 9.0);
        assert_eq!(height(TuckStyle::Hidden, 9.0), 0.0);
        let usual = TuckSettings::default();
        assert_eq!(usual.strip_width(240.0), 240.0);
        assert_eq!(
            TuckSettings {
                lip_width: 160.0,
                ..usual
            }
            .strip_width(240.0),
            160.0
        );
    }

    #[test]
    fn touching_the_strip_waits_150_ms_and_opens_the_panel_only_when_asked_to() {
        let usual = TuckSettings::default();
        assert_eq!(
            usual.reach(80.0, false),
            Reach {
                out_ms: 150.0,
                open_ms: None
            }
        );
        let opens = TuckSettings {
            touched: Touched::Opens,
            ..usual
        };
        assert_eq!(opens.reach(80.0, false).open_ms, Some(80.0));
        assert_eq!(opens.reach(80.0, true).open_ms, None);
        let far = TuckSettings {
            touch_delay_ms: 5_000.0,
            ..usual
        };
        assert_eq!(far.cleaned().touch_delay_ms, 1_000.0);
    }

    #[test]
    fn it_waits_for_busy_plugins_by_default_and_reads_an_older_file_the_same_way() {
        let usual = TuckSettings::default();
        assert!(usual.waits);
        assert!(usual.waits_for(true) && !usual.waits_for(false));
        let ignores = TuckSettings {
            waits: false,
            ..usual
        };
        assert!(!ignores.waits_for(true));
        let older: TuckSettings =
            serde_json::from_str(r#"{ "idle_seconds": 30.0 }"#).expect("an older file");
        assert!(older.waits && older.idle_seconds == 30.0);
        let switched_off: TuckSettings =
            serde_json::from_str(r#"{ "waits": false }"#).expect("saved off");
        assert!(!switched_off.waits);
    }
}
