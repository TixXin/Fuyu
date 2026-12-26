use super::lane::Lane;

const SECOND: f64 = 1000.0;
const MINUTE: f64 = 60.0 * SECOND;

pub const TITLE_MAX: usize = 64;
pub const BODY_MAX: usize = 140;
pub const BUTTONS_MAX: usize = 2;
pub const REQUEST_BUTTONS_MAX: usize = 6;
pub const BUTTON_MAX: usize = 24;
pub const LINE_MAX: usize = 64;
pub const LINE_PARTS_MAX: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Line,
    Glow,
    Progress,
    Status,
    UrgentCard,
    Tint,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

impl Part {
    pub fn lasts_ms(self, lane: Lane, asked_ms: Option<f64>) -> Option<f64> {
        let (usual, longest) = match (self, lane) {
            (Self::Line, Lane::Ambient) => (None, MINUTE * 60.0),
            (Self::Line, Lane::Ongoing) => (Some(MINUTE), MINUTE * 60.0),
            (Self::Line, Lane::NeedsYou) => (Some(SECOND * 30.0), MINUTE * 5.0),
            (Self::Glow, _) => (Some(SECOND * 15.0), MINUTE * 5.0),
            (Self::Progress, _) => (Some(SECOND * 120.0), f64::INFINITY),
            (Self::Status, _) => (Some(MINUTE), MINUTE * 5.0),
            (Self::UrgentCard, _) => (Some(SECOND * 30.0), MINUTE * 5.0),
            (Self::Tint, _) => (None, MINUTE * 60.0),
            (Self::Hold, _) => (Some(MINUTE), MINUTE * 5.0),
        };
        asked_ms
            .filter(|asked| asked.is_finite() && *asked > 0.0)
            .map(|asked| asked.min(longest))
            .or(usual)
    }
}

pub fn cut(text: &str, most: usize) -> String {
    let flat = text
        .split(char::is_whitespace)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if flat.chars().count() <= most {
        return flat;
    }
    let mut short: String = flat.chars().take(most.saturating_sub(1)).collect();
    short.truncate(short.trim_end().len());
    short.push('…');
    short
}
