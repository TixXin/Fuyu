use super::frame::Frame;
use crate::board::size::{PADDING_X, PADDING_Y, WidgetSize};

const LARGEST: f64 = 1.15;
const SMALLEST: f64 = 0.85;
const LEAST: f64 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub size: WidgetSize,
    pub scale: f64,
    pub room: (f64, f64),
}

pub fn usual(size: WidgetSize) -> (f64, f64) {
    match size {
        WidgetSize::S => (208.0, 144.0),
        WidgetSize::M => (320.0, 176.0),
        WidgetSize::L => (320.0, 272.0),
        WidgetSize::W => (480.0, 160.0),
    }
}

fn inside(frame: &Frame) -> (f64, f64) {
    (
        (frame.width - 2.0 * PADDING_X).max(0.0),
        (frame.height - 2.0 * PADDING_Y).max(0.0),
    )
}

fn stretch(size: WidgetSize, (width, height): (f64, f64)) -> f64 {
    let (across, down) = size.content();
    (width / across).min(height / down)
}

pub fn fit(frame: &Frame, offered: &[WidgetSize]) -> Fit {
    let offered = if offered.is_empty() {
        &WidgetSize::ALL
    } else {
        offered
    };
    let inner = inside(frame);
    let cells = |size: &WidgetSize| size.columns() * size.rows();
    let roomy = offered
        .iter()
        .copied()
        .filter(|size| stretch(*size, inner) >= SMALLEST)
        .max_by(|one, other| {
            let wider = stretch(*one, inner).total_cmp(&stretch(*other, inner));
            cells(one).cmp(&cells(other)).then(wider)
        });
    let size = roomy
        .or_else(|| offered.iter().copied().min_by_key(cells))
        .unwrap_or_default();
    let scale = stretch(size, inner).clamp(LEAST, LARGEST);
    Fit {
        size,
        scale,
        room: (inner.0 / scale, inner.1 / scale),
    }
}
