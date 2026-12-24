use serde::Serialize;

use crate::win32::taskbar_uia::COVER_PERCENT;

const HIDDEN_THICKNESS: i32 = 4;
const UNKNOWN_TRAY_SHARE: i32 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub(crate) const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    fn width(self) -> i32 {
        self.right - self.left
    }

    fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub(crate) fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BarEdge {
    Bottom,
    Top,
    Left,
    Right,
}

impl BarEdge {
    pub(crate) fn horizontal(self) -> bool {
        matches!(self, Self::Bottom | Self::Top)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub start: i32,
    pub end: i32,
}

impl Span {
    pub(crate) fn len(self) -> i32 {
        self.end - self.start
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartRole {
    Obstacle,
    Tray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub role: PartRole,
    pub rect: Rect,
}

pub(crate) fn bar_edge(bar: Rect, monitor: Rect) -> BarEdge {
    if bar.width() >= bar.height() {
        if bar.top - monitor.top < monitor.bottom - bar.bottom {
            BarEdge::Top
        } else {
            BarEdge::Bottom
        }
    } else if bar.left - monitor.left < monitor.right - bar.right {
        BarEdge::Left
    } else {
        BarEdge::Right
    }
}

pub(crate) fn is_hidden(bar: Rect, monitor: Rect, edge: BarEdge) -> bool {
    let visible = if edge.horizontal() {
        bar.bottom.min(monitor.bottom) - bar.top.max(monitor.top)
    } else {
        bar.right.min(monitor.right) - bar.left.max(monitor.left)
    };
    visible < HIDDEN_THICKNESS
}

pub(crate) fn along(rect: Rect, horizontal: bool) -> Span {
    if horizontal {
        Span { start: rect.left, end: rect.right }
    } else {
        Span { start: rect.top, end: rect.bottom }
    }
}

pub(crate) fn covers_bar(rect: Rect, bar: Rect, horizontal: bool) -> bool {
    let (span, whole) = (along(rect, horizontal), along(bar, horizontal));
    let shared = span.end.min(whole.end) - span.start.max(whole.start);
    i64::from(shared) * 100 >= i64::from(whole.len()) * COVER_PERCENT
}

pub(crate) fn guessed_parts(bar: Rect, tray: Option<Rect>, horizontal: bool) -> Vec<Part> {
    let whole = along(bar, horizontal);
    let buttons = Span { start: whole.start, end: whole.start + whole.len() / 2 };
    let tray = tray
        .map(|tray| along(tray, horizontal))
        .filter(|tray| tray.start > buttons.end && tray.start < whole.end)
        .unwrap_or(Span { start: whole.end - whole.len() / UNKNOWN_TRAY_SHARE, end: whole.end });
    vec![
        Part { role: PartRole::Obstacle, rect: place(bar, horizontal, buttons) },
        Part { role: PartRole::Tray, rect: place(bar, horizontal, tray) },
    ]
}

pub(crate) fn tray_start(parts: &[Part], horizontal: bool) -> Option<i32> {
    parts
        .iter()
        .filter(|part| part.role == PartRole::Tray)
        .map(|part| along(part.rect, horizontal).start)
        .min()
}

pub(crate) fn free_spans(bar: Rect, parts: &[Part], horizontal: bool, margin: i32) -> Vec<Span> {
    let whole = along(bar, horizontal);
    let mut taken: Vec<Span> = parts
        .iter()
        .map(|part| along(part.rect, horizontal))
        .filter(|span| span.end > whole.start && span.start < whole.end)
        .map(|span| Span { start: span.start - margin, end: span.end + margin })
        .collect();
    taken.sort_by_key(|span| span.start);
    let mut free = Vec::new();
    let mut cursor = whole.start + margin;
    for span in taken {
        if span.start > cursor {
            free.push(Span { start: cursor, end: span.start });
        }
        cursor = cursor.max(span.end);
    }
    let last = whole.end - margin;
    if last > cursor {
        free.push(Span { start: cursor, end: last });
    }
    free
}

fn try_order(free: &[Span], tray_start: Option<i32>) -> Vec<usize> {
    let preferred = match tray_start {
        Some(tray) => free.iter().rposition(|span| span.end <= tray),
        None => free.len().checked_sub(1),
    };
    let mut rest: Vec<usize> = (0..free.len()).filter(|index| Some(*index) != preferred).collect();
    rest.sort_by_key(|index| std::cmp::Reverse(free[*index].len()));
    preferred.into_iter().chain(rest).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Want {
    pub size: i32,
    pub min: i32,
    pub prefer: Option<i32>,
}

pub(crate) fn longest(free: &[Span]) -> i32 {
    free.iter().map(|span| span.len()).max().unwrap_or(0)
}

fn size_that_fits(free: &[Span], want: Want) -> i32 {
    let room = longest(free);
    if room >= want.size || room < want.min {
        want.size
    } else {
        room
    }
}

fn take_near(free: &mut Vec<Span>, size: i32, center: i32, spacing: i32) -> Option<Span> {
    let (index, start) = free
        .iter()
        .enumerate()
        .filter(|(_, span)| span.len() >= size)
        .map(|(index, span)| (index, (center - size / 2).clamp(span.start, span.end - size)))
        .min_by_key(|(_, start)| (start + size / 2 - center).abs())?;
    let span = free.remove(index);
    let placed = Span { start, end: start + size };
    let right = Span { start: placed.end + spacing, end: span.end };
    let left = Span { start: span.start, end: placed.start - spacing };
    if right.len() > 0 {
        free.insert(index, right);
    }
    if left.len() > 0 {
        free.insert(index, left);
    }
    Some(placed)
}

fn take_from_tray(free: &mut Vec<Span>, tray_start: Option<i32>, size: i32, spacing: i32) -> Option<Span> {
    let index = try_order(free, tray_start).into_iter().find(|index| free[*index].len() >= size)?;
    let span = &mut free[index];
    let placed = Span { start: span.end - size, end: span.end };
    span.end = placed.start - spacing;
    if span.len() <= 0 {
        free.remove(index);
    }
    Some(placed)
}

pub(crate) fn arrange(free: &[Span], tray_start: Option<i32>, wants: &[Want], spacing: i32) -> Vec<Option<Span>> {
    let mut free = free.to_vec();
    let mut order: Vec<usize> = (0..wants.len()).collect();
    order.sort_by_key(|index| wants[*index].prefer.is_none());
    let mut placed = vec![None; wants.len()];
    for index in order {
        let want = wants[index];
        let size = size_that_fits(&free, want);
        placed[index] = match want.prefer {
            Some(center) => take_near(&mut free, size, center, spacing),
            None => take_from_tray(&mut free, tray_start, size, spacing),
        };
    }
    placed
}

pub(crate) fn place(bar: Rect, horizontal: bool, span: Span) -> Rect {
    if horizontal {
        Rect::new(span.start, bar.top, span.end, bar.bottom)
    } else {
        Rect::new(bar.left, span.start, bar.right, span.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: Rect = Rect::new(0, 0, 3840, 2160);
    const BAR: Rect = Rect::new(0, 2100, 3840, 2160);

    fn fixed(sizes: &[i32]) -> Vec<Want> {
        sizes.iter().map(|size| Want { size: *size, min: *size, prefer: None }).collect()
    }

    fn part(role: PartRole, start: i32, end: i32) -> Part {
        Part { role, rect: Rect::new(start, 2100, end, 2160) }
    }

    fn left_aligned() -> Vec<Part> {
        vec![
            part(PartRole::Obstacle, 0, 69),
            part(PartRole::Obstacle, 69, 179),
            part(PartRole::Obstacle, 179, 1236),
            part(PartRole::Tray, 3279, 3734),
            part(PartRole::Tray, 3734, 3840),
        ]
    }

    fn centered() -> Vec<Part> {
        vec![
            part(PartRole::Obstacle, 0, 200),
            part(PartRole::Obstacle, 1500, 2300),
            part(PartRole::Tray, 3279, 3840),
        ]
    }

    #[test]
    fn reads_which_edge_the_bar_is_on() {
        assert_eq!(bar_edge(BAR, MONITOR), BarEdge::Bottom);
        assert_eq!(bar_edge(Rect::new(0, 0, 3840, 60), MONITOR), BarEdge::Top);
        assert_eq!(bar_edge(Rect::new(0, 0, 80, 2160), MONITOR), BarEdge::Left);
        assert_eq!(bar_edge(Rect::new(3760, 0, 3840, 2160), MONITOR), BarEdge::Right);
    }

    #[test]
    fn an_auto_hidden_bar_shows_only_a_sliver() {
        assert!(!is_hidden(BAR, MONITOR, BarEdge::Bottom));
        assert!(is_hidden(Rect::new(0, 2158, 3840, 2218), MONITOR, BarEdge::Bottom));
    }

    #[test]
    fn free_spans_skip_buttons_and_tray_with_a_margin() {
        let free = free_spans(BAR, &left_aligned(), true, 8);
        assert_eq!(free, vec![Span { start: 1244, end: 3271 }]);
        let free = free_spans(BAR, &centered(), true, 8);
        assert_eq!(free, vec![Span { start: 208, end: 1492 }, Span { start: 2308, end: 3271 }]);
    }

    #[test]
    fn first_item_sits_next_to_the_tray() {
        let parts = left_aligned();
        let free = free_spans(BAR, &parts, true, 8);
        let placed = arrange(&free, tray_start(&parts, true), &fixed(&[400, 300]), 8);
        assert_eq!(placed, vec![Some(Span { start: 2871, end: 3271 }), Some(Span { start: 2563, end: 2863 })]);
    }

    #[test]
    fn centered_bar_falls_back_to_the_wider_left_gap() {
        let parts = centered();
        let free = free_spans(BAR, &parts, true, 8);
        let placed = arrange(&free, tray_start(&parts, true), &fixed(&[900, 1100, 2000]), 8);
        assert_eq!(placed[0], Some(Span { start: 2371, end: 3271 }));
        assert_eq!(placed[1], Some(Span { start: 392, end: 1492 }));
        assert_eq!(placed[2], None);
    }

    #[test]
    fn without_a_tray_the_last_gap_is_preferred() {
        let parts = vec![part(PartRole::Obstacle, 0, 500)];
        let free = free_spans(BAR, &parts, true, 0);
        assert_eq!(arrange(&free, tray_start(&parts, true), &fixed(&[100]), 0), vec![Some(Span { start: 3740, end: 3840 })]);
    }

    #[test]
    fn vertical_bars_use_the_vertical_axis() {
        let bar = Rect::new(0, 0, 80, 2160);
        let parts = vec![
            Part { role: PartRole::Obstacle, rect: Rect::new(0, 0, 80, 600) },
            Part { role: PartRole::Tray, rect: Rect::new(0, 1800, 80, 2160) },
        ];
        let free = free_spans(bar, &parts, false, 0);
        let placed = arrange(&free, tray_start(&parts, false), &fixed(&[200]), 0);
        assert_eq!(placed, vec![Some(Span { start: 1600, end: 1800 })]);
        assert_eq!(place(bar, false, Span { start: 1600, end: 1800 }), Rect::new(0, 1600, 80, 1800));
    }

    #[test]
    fn only_something_as_long_as_the_bar_counts_as_covering_it() {
        let covers = |start, end| covers_bar(Rect::new(start, 2100, end, 2160), BAR, true);
        assert!(covers(0, 3840));
        assert!(covers(-20, 3860));
        assert!(covers(100, 3700));
        assert!(!covers(0, 3000));
        assert!(!covers(2600, 3270));
        assert!(!covers(3840, 7680));
    }

    #[test]
    fn an_unread_bar_leaves_room_only_next_to_the_tray() {
        let want = fixed(&[400]);
        let parts = guessed_parts(BAR, Some(Rect::new(3300, 2100, 3840, 2160)), true);
        let free = free_spans(BAR, &parts, true, 8);
        assert_eq!(arrange(&free, tray_start(&parts, true), &want, 8), vec![Some(Span { start: 2892, end: 3292 })]);
        let parts = guessed_parts(BAR, None, true);
        let free = free_spans(BAR, &parts, true, 8);
        assert_eq!(arrange(&free, tray_start(&parts, true), &want, 8), vec![Some(Span { start: 2664, end: 3064 })]);
        let near_start = [Want { size: 400, min: 400, prefer: Some(300) }];
        assert_eq!(arrange(&free, tray_start(&parts, true), &near_start, 8), vec![Some(Span { start: 1928, end: 2328 })]);
    }

    #[test]
    fn an_item_that_can_shrink_takes_the_longest_gap_and_gives_up_below_its_smallest_size() {
        let free = [Span { start: 100, end: 160 }, Span { start: 900, end: 1100 }];
        let place = |size, min, prefer| arrange(&free, Some(3000), &[Want { size, min, prefer }], 8)[0];
        assert_eq!(longest(&free), 200);
        assert_eq!(place(400, 66, None), Some(Span { start: 900, end: 1100 }));
        assert_eq!(place(400, 66, Some(120)), Some(Span { start: 900, end: 1100 }));
        assert_eq!(place(150, 66, Some(1000)), Some(Span { start: 925, end: 1075 }));
        assert_eq!(place(400, 201, None), None);
        assert_eq!(arrange(&[], None, &[Want { size: 400, min: 66, prefer: None }], 8), vec![None]);
    }

    #[test]
    fn a_preferred_item_takes_the_nearest_room_and_the_rest_pack_from_the_tray() {
        let parts = centered();
        let free = free_spans(BAR, &parts, true, 8);
        let wants = [Want { size: 300, min: 300, prefer: None }, Want { size: 400, min: 400, prefer: Some(1000) }];
        let placed = arrange(&free, tray_start(&parts, true), &wants, 8);
        assert_eq!(placed[1], Some(Span { start: 800, end: 1200 }));
        assert_eq!(placed[0], Some(Span { start: 2971, end: 3271 }));
    }

    #[test]
    fn a_preference_over_an_obstacle_slides_to_the_closest_edge_of_the_free_room() {
        let parts = centered();
        let free = free_spans(BAR, &parts, true, 8);
        let placed = arrange(&free, tray_start(&parts, true), &[Want { size: 400, min: 400, prefer: Some(1600) }], 8);
        assert_eq!(placed, vec![Some(Span { start: 1092, end: 1492 })]);
        let placed = arrange(&free, tray_start(&parts, true), &[Want { size: 400, min: 400, prefer: Some(2250) }], 8);
        assert_eq!(placed, vec![Some(Span { start: 2308, end: 2708 })]);
    }
}
