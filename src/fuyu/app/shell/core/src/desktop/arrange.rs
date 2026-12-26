use super::{
    GAP, MARGIN, NEAR, STEP,
    frame::{Canvas, Frame, grid},
};

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Limits {
    pub(super) fn of(canvas: Canvas, width: f64, height: f64) -> Self {
        let last =
            |whole: f64, part: f64| (((whole - part - MARGIN) / STEP).floor() * STEP).max(MARGIN);
        Self {
            left: MARGIN,
            right: last(canvas.width, width),
            top: MARGIN,
            bottom: last(canvas.height, height),
        }
    }
}

type Span = (f64, f64);

fn across(others: &[Frame]) -> Vec<Span> {
    others.iter().map(|one| (one.left, one.right())).collect()
}

fn down(others: &[Frame]) -> Vec<Span> {
    others.iter().map(|one| (one.top, one.bottom())).collect()
}

fn pulled(raw: f64, length: f64, spans: &[Span], least: f64, most: f64) -> Option<f64> {
    let beside = spans
        .iter()
        .flat_map(|(start, end)| [*start, end - length, end + GAP, start - GAP - length]);
    [least, most]
        .into_iter()
        .chain(beside)
        .filter(|target| (least..=most).contains(target) && (target - raw).abs() <= NEAR)
        .min_by(|one, other| (one - raw).abs().total_cmp(&(other - raw).abs()))
}

fn pulls(raw: Frame, others: &[Frame], limits: Limits) -> (Option<f64>, Option<f64>) {
    (
        pulled(
            raw.left,
            raw.width,
            &across(others),
            limits.left,
            limits.right,
        ),
        pulled(
            raw.top,
            raw.height,
            &down(others),
            limits.top,
            limits.bottom,
        ),
    )
}

pub fn carried(raw: Frame, others: &[Frame], canvas: Canvas) -> Frame {
    let (left, top) = pulls(raw, others, Limits::of(canvas, raw.width, raw.height));
    raw.at(left.unwrap_or(raw.left), top.unwrap_or(raw.top))
}

pub fn landed(raw: Frame, others: &[Frame], canvas: Canvas) -> Option<Frame> {
    let (left, top) = pulls(raw, others, Limits::of(canvas, raw.width, raw.height));
    let wanted = raw.at(
        left.unwrap_or_else(|| grid(raw.left)),
        top.unwrap_or_else(|| grid(raw.top)),
    );
    cleared(wanted, others, canvas, GAP)
}

pub fn cleared(wanted: Frame, others: &[Frame], canvas: Canvas, gap: f64) -> Option<Frame> {
    let limits = Limits::of(canvas, wanted.width, wanted.height);
    let inside = wanted.at(
        wanted.left.clamp(limits.left, limits.right),
        wanted.top.clamp(limits.top, limits.bottom),
    );
    if !others.iter().any(|other| inside.meets(other, gap)) {
        return Some(inside);
    }
    nearest(inside, others, limits)
}

fn stops(wanted: f64, length: f64, spans: &[Span], least: f64, most: f64, gap: f64) -> Vec<f64> {
    let beside = spans
        .iter()
        .flat_map(|(start, end)| [end + gap, start - gap - length])
        .flat_map(|value| [(value / STEP).floor() * STEP, (value / STEP).ceil() * STEP]);
    let mut found: Vec<f64> = [wanted, least, most]
        .into_iter()
        .chain(beside)
        .filter(|value| (least..=most).contains(value))
        .collect();
    found.sort_by(f64::total_cmp);
    found.dedup();
    found
}

fn nearest(wanted: Frame, others: &[Frame], limits: Limits) -> Option<Frame> {
    [GAP, 0.0].into_iter().find_map(|gap| {
        let lefts = stops(
            wanted.left,
            wanted.width,
            &across(others),
            limits.left,
            limits.right,
            gap,
        );
        let tops = stops(
            wanted.top,
            wanted.height,
            &down(others),
            limits.top,
            limits.bottom,
            gap,
        );
        let far =
            |spot: &Frame| (spot.left - wanted.left).powi(2) + (spot.top - wanted.top).powi(2);
        tops.iter()
            .flat_map(|top| lefts.iter().map(|left| wanted.at(*left, *top)))
            .filter(|spot| !others.iter().any(|other| spot.meets(other, gap)))
            .min_by(|one, other| far(one).total_cmp(&far(other)))
    })
}
