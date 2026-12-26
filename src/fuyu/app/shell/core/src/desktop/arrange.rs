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
        let span = |spare: f64| {
            let margin = (spare / 2.0).clamp(0.0, MARGIN);
            let last = ((spare - margin) / STEP).floor() * STEP;
            (margin, last.max(margin))
        };
        let (left, right) = span(canvas.width - width);
        let (top, bottom) = span(canvas.height - height);
        Self {
            left,
            right,
            top,
            bottom,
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
    if !canvas.is_good()
        || !wanted.is_good()
        || wanted.width > canvas.width
        || wanted.height > canvas.height
    {
        return None;
    }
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

fn stops(
    wanted: f64,
    length: f64,
    spans: &[Span],
    (least, most): Span,
    gap: f64,
    snap: bool,
) -> Vec<f64> {
    let mut found = vec![wanted, least, most];
    for &(start, end) in spans {
        for edge in [end + gap, start - gap - length] {
            if snap {
                found.extend([(edge / STEP).floor() * STEP, (edge / STEP).ceil() * STEP]);
            } else {
                found.push(edge);
            }
        }
    }
    found.retain(|value| (least..=most).contains(value));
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
            (limits.left, limits.right),
            gap,
            true,
        );
        let tops = stops(
            wanted.top,
            wanted.height,
            &down(others),
            (limits.top, limits.bottom),
            gap,
            true,
        );
        let far =
            |spot: &Frame| (spot.left - wanted.left).powi(2) + (spot.top - wanted.top).powi(2);
        tops.iter()
            .flat_map(|top| lefts.iter().map(|left| wanted.at(*left, *top)))
            .filter(|spot| !others.iter().any(|other| spot.meets(other, gap)))
            .min_by(|one, other| far(one).total_cmp(&far(other)))
    })
}

pub(super) fn placed(wanted: Frame, others: &[Frame], canvas: Canvas, gap: f64) -> Frame {
    if !canvas.is_good() || !wanted.is_good() {
        return Frame::default();
    }
    let sized = Frame {
        width: wanted.width.min(canvas.width),
        height: wanted.height.min(canvas.height),
        ..wanted
    };
    if let Some(free) = cleared(sized, others, canvas, gap) {
        return free;
    }
    let right = canvas.width - sized.width;
    let bottom = canvas.height - sized.height;
    let inside = sized.at(sized.left.clamp(0.0, right), sized.top.clamp(0.0, bottom));
    let lefts = stops(inside.left, sized.width, &across(others), (0.0, right), 0.0, false);
    let tops = stops(inside.top, sized.height, &down(others), (0.0, bottom), 0.0, false);
    let mut best = inside;
    let mut score = (f64::INFINITY, f64::INFINITY);
    for top in tops {
        for &left in &lefts {
            let spot = sized.at(left, top);
            let overlap = others.iter().map(|other| spot.overlap(other)).sum::<f64>();
            let distance = (left - inside.left).powi(2) + (top - inside.top).powi(2);
            if (overlap, distance) < score {
                best = spot;
                score = (overlap, distance);
            }
        }
    }
    best
}
