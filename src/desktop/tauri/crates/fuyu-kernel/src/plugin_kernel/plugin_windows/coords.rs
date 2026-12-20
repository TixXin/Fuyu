use super::hit_test::DisplayWorkArea;

const EDGE_TOLERANCE: i32 = 2;
const OVERLAP_EPS: f64 = 1e-6;

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicalMonitor {
    pub id: String,
    pub monitor_key: String,
    pub name: Option<String>,
    pub primary: bool,
    pub bounds: (i32, i32, i32, i32),
    pub work: (i32, i32, i32, i32),
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MappedDisplay {
    pub id: String,
    pub monitor_key: String,
    pub name: Option<String>,
    pub primary: bool,
    pub phys_bounds: (i32, i32, i32, i32),
    pub phys_work: (i32, i32, i32, i32),
    pub scale: f64,
    pub logical_x: f64,
    pub logical_y: f64,
    pub logical_width: f64,
    pub logical_height: f64,
    pub work_x: f64,
    pub work_y: f64,
    pub work_width: f64,
    pub work_height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplaySpace {
    displays: Vec<MappedDisplay>,
}

#[derive(Debug, Clone, Copy)]
struct PlacedRect {
    idx: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn sanitize_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn spans_overlap(a_start: i32, a_size: i32, b_start: i32, b_size: i32) -> bool {
    let a_end = i64::from(a_start) + i64::from(a_size.max(1));
    let b_end = i64::from(b_start) + i64::from(b_size.max(1));
    a_end.min(b_end) > i64::from(a_start).max(i64::from(b_start))
}

fn phys_rects_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    spans_overlap(a.0, a.2, b.0, b.2) && spans_overlap(a.1, a.3, b.1, b.3)
}

fn any_phys_overlap(monitors: &[PhysicalMonitor]) -> bool {
    for i in 0..monitors.len() {
        for j in (i + 1)..monitors.len() {
            if phys_rects_overlap(monitors[i].bounds, monitors[j].bounds) {
                return true;
            }
        }
    }
    false
}

fn logical_rects_overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    let ox = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let oy = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    ox > OVERLAP_EPS && oy > OVERLAP_EPS
}

fn overlaps_any(x: f64, y: f64, w: f64, h: f64, placed: &[PlacedRect]) -> Option<PlacedRect> {
    placed
        .iter()
        .copied()
        .find(|other| logical_rects_overlap((x, y, w, h), (other.x, other.y, other.w, other.h)))
}

#[expect(clippy::too_many_arguments, reason = "axis alignment across two scaled monitor spans")]
fn align_perpendicular_axis(
    a_start: i32,
    a_size: i32,
    a_scale: f64,
    a_logical_start: f64,
    a_logical_size: f64,
    b_start: i32,
    b_size: i32,
    b_scale: f64,
    b_logical_size: f64,
) -> f64 {
    if (b_start - a_start).abs() <= EDGE_TOLERANCE {
        return a_logical_start;
    }
    let a_end = i64::from(a_start) + i64::from(a_size.max(1));
    let b_end = i64::from(b_start) + i64::from(b_size.max(1));
    if (b_end - a_end).abs() <= i64::from(EDGE_TOLERANCE) {
        return a_logical_start + a_logical_size - b_logical_size;
    }
    let overlap_start = f64::from(a_start.max(b_start));
    let overlap_end = a_end.min(b_end) as f64;
    let ref_phys = (overlap_start + overlap_end) * 0.5;
    a_logical_start + (ref_phys - f64::from(a_start)) / a_scale - (ref_phys - f64::from(b_start)) / b_scale
}

fn try_place_adjacent(
    anchor: &PhysicalMonitor,
    anchor_scale: f64,
    anchor_pos: (f64, f64),
    candidate: &PhysicalMonitor,
    candidate_scale: f64,
) -> Option<(f64, f64)> {
    let (ax, ay, aw, ah) = anchor.bounds;
    let (bx, by, bw, bh) = candidate.bounds;
    let aw = aw.max(1);
    let ah = ah.max(1);
    let bw = bw.max(1);
    let bh = bh.max(1);
    let alw = f64::from(aw) / anchor_scale;
    let alh = f64::from(ah) / anchor_scale;
    let blw = f64::from(bw) / candidate_scale;
    let blh = f64::from(bh) / candidate_scale;

    if spans_overlap(ay, ah, by, bh) {
        if (i64::from(bx) - (i64::from(ax) + i64::from(aw))).abs() <= i64::from(EDGE_TOLERANCE) {
            let ly = align_perpendicular_axis(ay, ah, anchor_scale, anchor_pos.1, alh, by, bh, candidate_scale, blh);
            return Some((anchor_pos.0 + alw, ly));
        }
        if ((i64::from(bx) + i64::from(bw)) - i64::from(ax)).abs() <= i64::from(EDGE_TOLERANCE) {
            let ly = align_perpendicular_axis(ay, ah, anchor_scale, anchor_pos.1, alh, by, bh, candidate_scale, blh);
            return Some((anchor_pos.0 - blw, ly));
        }
    }

    if spans_overlap(ax, aw, bx, bw) {
        if (i64::from(by) - (i64::from(ay) + i64::from(ah))).abs() <= i64::from(EDGE_TOLERANCE) {
            let lx = align_perpendicular_axis(ax, aw, anchor_scale, anchor_pos.0, alw, bx, bw, candidate_scale, blw);
            return Some((lx, anchor_pos.1 + alh));
        }
        if ((i64::from(by) + i64::from(bh)) - i64::from(ay)).abs() <= i64::from(EDGE_TOLERANCE) {
            let lx = align_perpendicular_axis(ax, aw, anchor_scale, anchor_pos.0, alw, bx, bw, candidate_scale, blw);
            return Some((lx, anchor_pos.1 - blh));
        }
    }

    None
}

fn rect_distance_sq(x: f64, y: f64, left: f64, top: f64, width: f64, height: f64) -> f64 {
    let right = left + width;
    let bottom = top + height;
    let dx = if x < left {
        left - x
    } else if x > right {
        x - right
    } else {
        0.0
    };
    let dy = if y < top {
        top - y
    } else if y > bottom {
        y - bottom
    } else {
        0.0
    };
    dx * dx + dy * dy
}

fn phys_contains(bounds: (i32, i32, i32, i32), px: f64, py: f64) -> bool {
    let left = f64::from(bounds.0);
    let top = f64::from(bounds.1);
    let right = left + f64::from(bounds.2.max(1));
    let bottom = top + f64::from(bounds.3.max(1));
    px >= left && px < right && py >= top && py < bottom
}

fn phys_center(bounds: (i32, i32, i32, i32)) -> (f64, f64) {
    (
        f64::from(bounds.0) + f64::from(bounds.2.max(1)) * 0.5,
        f64::from(bounds.1) + f64::from(bounds.3.max(1)) * 0.5,
    )
}

fn phys_center_distance_sq(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> f64 {
    let (acx, acy) = phys_center(a);
    let (bcx, bcy) = phys_center(b);
    let dx = acx - bcx;
    let dy = acy - bcy;
    dx * dx + dy * dy
}

fn resolve_overlap_position(
    initial: (f64, f64),
    size: (f64, f64),
    cand_phys: (i32, i32, i32, i32),
    monitors: &[PhysicalMonitor],
    placed: &[PlacedRect],
) -> (f64, f64) {
    let (lw, lh) = size;
    let (mut x, mut y) = initial;
    let max_steps = placed.len().saturating_mul(4).saturating_add(4);
    let (ccx, ccy) = phys_center(cand_phys);

    for _ in 0..max_steps {
        let Some(blocker) = overlaps_any(x, y, lw, lh, placed) else {
            return (x, y);
        };
        let (bcx, bcy) = phys_center(monitors[blocker.idx].bounds);
        let dx_phys = ccx - bcx;
        let dy_phys = ccy - bcy;
        let candidates = [
            (blocker.x + blocker.w, y, dx_phys >= 0.0),
            (blocker.x - lw, y, dx_phys < 0.0),
            (x, blocker.y + blocker.h, dy_phys >= 0.0),
            (x, blocker.y - lh, dy_phys < 0.0),
        ];
        let best = candidates
            .into_iter()
            .min_by(|a, b| {
                let a_clear = overlaps_any(a.0, a.1, lw, lh, placed).is_none();
                let b_clear = overlaps_any(b.0, b.1, lw, lh, placed).is_none();
                let a_dist = (a.0 - initial.0).hypot(a.1 - initial.1);
                let b_dist = (b.0 - initial.0).hypot(b.1 - initial.1);
                b_clear
                    .cmp(&a_clear)
                    .then_with(|| b.2.cmp(&a.2))
                    .then_with(|| a_dist.total_cmp(&b_dist))
            });
        if let Some((nx, ny, _)) = best {
            x = nx;
            y = ny;
        } else {
            break;
        }
    }

    if overlaps_any(x, y, lw, lh, placed).is_none() {
        return (x, y);
    }

    let min_x = placed.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let max_x = placed.iter().map(|r| r.x + r.w).fold(f64::NEG_INFINITY, f64::max);
    let min_y = placed.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let max_y = placed.iter().map(|r| r.y + r.h).fold(f64::NEG_INFINITY, f64::max);
    let fallbacks = [(max_x, y), (min_x - lw, y), (x, max_y), (x, min_y - lh)];
    fallbacks
        .into_iter()
        .min_by(|a, b| {
            let da = (a.0 - initial.0).hypot(a.1 - initial.1);
            let db = (b.0 - initial.0).hypot(b.1 - initial.1);
            da.total_cmp(&db)
        })
        .unwrap_or((max_x, y))
}

impl DisplaySpace {
    pub fn from_monitors(monitors: &[PhysicalMonitor]) -> Self {
        if monitors.is_empty() {
            return Self { displays: Vec::new() };
        }
        let scales: Vec<f64> = monitors.iter().map(|m| sanitize_scale(m.scale)).collect();
        let root_idx = monitors
            .iter()
            .position(|m| m.primary)
            .or_else(|| monitors.iter().position(|m| phys_contains(m.bounds, 0.0, 0.0)))
            .unwrap_or(0);
        let root_scale = scales[root_idx];
        let uniform_scale = scales.iter().all(|&s| (s - root_scale).abs() < 1e-9);

        let mut placed: Vec<Option<(f64, f64)>> = vec![None; monitors.len()];
        if uniform_scale && !any_phys_overlap(monitors) {
            for (idx, monitor) in monitors.iter().enumerate() {
                let s = scales[idx];
                placed[idx] = Some((f64::from(monitor.bounds.0) / s, f64::from(monitor.bounds.1) / s));
            }
        } else {
            let mut placed_order: Vec<PlacedRect> = Vec::with_capacity(monitors.len());
            let logical_size_of = |idx: usize| {
                let s = scales[idx];
                (
                    f64::from(monitors[idx].bounds.2.max(1)) / s,
                    f64::from(monitors[idx].bounds.3.max(1)) / s,
                )
            };
            let root_pos = (
                f64::from(monitors[root_idx].bounds.0) / root_scale,
                f64::from(monitors[root_idx].bounds.1) / root_scale,
            );
            let (rw, rh) = logical_size_of(root_idx);
            placed[root_idx] = Some(root_pos);
            placed_order.push(PlacedRect { idx: root_idx, x: root_pos.0, y: root_pos.1, w: rw, h: rh });

            while placed_order.len() < monitors.len() {
                let mut clean_pick: Option<(usize, (f64, f64))> = None;
                'search_clean: for anchor in &placed_order {
                    for idx in 0..monitors.len() {
                        if placed[idx].is_some() {
                            continue;
                        }
                        if let Some(pos) = try_place_adjacent(
                            &monitors[anchor.idx],
                            scales[anchor.idx],
                            (anchor.x, anchor.y),
                            &monitors[idx],
                            scales[idx],
                        ) {
                            let (lw, lh) = logical_size_of(idx);
                            if overlaps_any(pos.0, pos.1, lw, lh, &placed_order).is_none() {
                                clean_pick = Some((idx, pos));
                                break 'search_clean;
                            }
                        }
                    }
                }

                if let Some((idx, pos)) = clean_pick {
                    let (lw, lh) = logical_size_of(idx);
                    placed[idx] = Some(pos);
                    placed_order.push(PlacedRect { idx, x: pos.0, y: pos.1, w: lw, h: lh });
                    continue;
                }

                let mut fallback_pick: Option<(usize, (f64, f64))> = None;
                'search_adj: for anchor in &placed_order {
                    for idx in 0..monitors.len() {
                        if placed[idx].is_some() {
                            continue;
                        }
                        if let Some(pos) = try_place_adjacent(
                            &monitors[anchor.idx],
                            scales[anchor.idx],
                            (anchor.x, anchor.y),
                            &monitors[idx],
                            scales[idx],
                        ) {
                            fallback_pick = Some((idx, pos));
                            break 'search_adj;
                        }
                    }
                }

                let (next_idx, initial_pos) = if let Some(pick) = fallback_pick {
                    pick
                } else {
                    let Some(next_idx) = placed.iter().position(Option::is_none) else {
                        break;
                    };
                    let anchor = placed_order
                        .iter()
                        .min_by(|a, b| {
                            phys_center_distance_sq(monitors[a.idx].bounds, monitors[next_idx].bounds)
                                .total_cmp(&phys_center_distance_sq(monitors[b.idx].bounds, monitors[next_idx].bounds))
                        })
                        .copied()
                        .unwrap_or(placed_order[0]);
                    let anchor_scale = scales[anchor.idx];
                    let (ax, ay, _, _) = monitors[anchor.idx].bounds;
                    let (bx, by, _, _) = monitors[next_idx].bounds;
                    (
                        next_idx,
                        (
                            anchor.x + f64::from(bx - ax) / anchor_scale,
                            anchor.y + f64::from(by - ay) / anchor_scale,
                        ),
                    )
                };

                let (lw, lh) = logical_size_of(next_idx);
                let resolved = resolve_overlap_position(
                    initial_pos,
                    (lw, lh),
                    monitors[next_idx].bounds,
                    monitors,
                    &placed_order,
                );
                placed[next_idx] = Some(resolved);
                placed_order.push(PlacedRect {
                    idx: next_idx,
                    x: resolved.0,
                    y: resolved.1,
                    w: lw,
                    h: lh,
                });
            }
        }

        let displays = monitors
            .iter()
            .enumerate()
            .map(|(idx, monitor)| {
                let scale = scales[idx];
                let (bx, by, bw, bh) = monitor.bounds;
                let (wx, wy, ww, wh) = monitor.work;
                let (lx, ly) = placed[idx].unwrap_or((f64::from(bx) / scale, f64::from(by) / scale));
                MappedDisplay {
                    id: monitor.id.clone(),
                    monitor_key: monitor.monitor_key.clone(),
                    name: monitor.name.clone(),
                    primary: monitor.primary,
                    phys_bounds: monitor.bounds,
                    phys_work: monitor.work,
                    scale,
                    logical_x: lx,
                    logical_y: ly,
                    logical_width: f64::from(bw.max(1)) / scale,
                    logical_height: f64::from(bh.max(1)) / scale,
                    work_x: lx + f64::from(wx - bx) / scale,
                    work_y: ly + f64::from(wy - by) / scale,
                    work_width: f64::from(ww.max(1)) / scale,
                    work_height: f64::from(wh.max(1)) / scale,
                }
            })
            .collect();
        Self { displays }
    }

    pub fn displays(&self) -> &[MappedDisplay] {
        &self.displays
    }

    pub fn work_areas(&self) -> Vec<DisplayWorkArea> {
        self.displays
            .iter()
            .map(|display| DisplayWorkArea {
                id: display.id.clone(),
                monitor_key: display.monitor_key.clone(),
                name: display.name.clone(),
                primary: display.primary,
                bounds_x: display.logical_x,
                bounds_y: display.logical_y,
                bounds_width: display.logical_width,
                bounds_height: display.logical_height,
                work_x: display.work_x,
                work_y: display.work_y,
                work_width: display.work_width,
                work_height: display.work_height,
            })
            .collect()
    }

    fn display_for_physical(&self, phys_x: f64, phys_y: f64) -> Option<&MappedDisplay> {
        self.displays
            .iter()
            .find(|display| phys_contains(display.phys_bounds, phys_x, phys_y))
            .or_else(|| {
                self.displays.iter().min_by(|a, b| {
                    let da = rect_distance_sq(
                        phys_x,
                        phys_y,
                        f64::from(a.phys_bounds.0),
                        f64::from(a.phys_bounds.1),
                        f64::from(a.phys_bounds.2.max(1)),
                        f64::from(a.phys_bounds.3.max(1)),
                    );
                    let db = rect_distance_sq(
                        phys_x,
                        phys_y,
                        f64::from(b.phys_bounds.0),
                        f64::from(b.phys_bounds.1),
                        f64::from(b.phys_bounds.2.max(1)),
                        f64::from(b.phys_bounds.3.max(1)),
                    );
                    da.total_cmp(&db)
                })
            })
    }

    fn display_containing_logical(&self, logical_x: f64, logical_y: f64) -> Option<&MappedDisplay> {
        self.displays.iter().find(|display| {
            logical_x >= display.logical_x
                && logical_x < display.logical_x + display.logical_width
                && logical_y >= display.logical_y
                && logical_y < display.logical_y + display.logical_height
        })
    }

    fn display_for_logical(&self, logical_x: f64, logical_y: f64) -> Option<(&MappedDisplay, bool)> {
        if let Some(display) = self.display_containing_logical(logical_x, logical_y) {
            return Some((display, true));
        }
        self.displays
            .iter()
            .min_by(|a, b| {
                let da = rect_distance_sq(
                    logical_x,
                    logical_y,
                    a.logical_x,
                    a.logical_y,
                    a.logical_width,
                    a.logical_height,
                );
                let db = rect_distance_sq(
                    logical_x,
                    logical_y,
                    b.logical_x,
                    b.logical_y,
                    b.logical_width,
                    b.logical_height,
                );
                da.total_cmp(&db)
            })
            .map(|display| (display, false))
    }

    pub fn physical_to_logical(&self, phys_x: f64, phys_y: f64) -> (f64, f64) {
        let Some(display) = self.display_for_physical(phys_x, phys_y) else {
            return (phys_x, phys_y);
        };
        (
            display.logical_x + (phys_x - f64::from(display.phys_bounds.0)) / display.scale,
            display.logical_y + (phys_y - f64::from(display.phys_bounds.1)) / display.scale,
        )
    }

    fn in_logical_bounding_box(&self, logical_x: f64, logical_y: f64) -> bool {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for display in &self.displays {
            min_x = min_x.min(display.logical_x);
            min_y = min_y.min(display.logical_y);
            max_x = max_x.max(display.logical_x + display.logical_width);
            max_y = max_y.max(display.logical_y + display.logical_height);
        }
        logical_x >= min_x && logical_x < max_x && logical_y >= min_y && logical_y < max_y
    }

    pub fn logical_to_physical(&self, logical_x: f64, logical_y: f64) -> (i32, i32, f64) {
        let Some((display, inside)) = self.display_for_logical(logical_x, logical_y) else {
            return (logical_x.round() as i32, logical_y.round() as i32, 1.0);
        };
        let mut px = display.phys_bounds.0 + ((logical_x - display.logical_x) * display.scale).round() as i32;
        let mut py = display.phys_bounds.1 + ((logical_y - display.logical_y) * display.scale).round() as i32;
        let max_px = display.phys_bounds.0 + display.phys_bounds.2.max(1) - 1;
        let max_py = display.phys_bounds.1 + display.phys_bounds.3.max(1) - 1;
        if inside {
            if px > max_px || py > max_py {
                let (back_x, back_y) = self.physical_to_logical(f64::from(px), f64::from(py));
                if (back_x - logical_x).abs() * display.scale > 1.0 + OVERLAP_EPS
                    || (back_y - logical_y).abs() * display.scale > 1.0 + OVERLAP_EPS
                {
                    px = px.clamp(display.phys_bounds.0, max_px);
                    py = py.clamp(display.phys_bounds.1, max_py);
                }
            }
        } else if self.in_logical_bounding_box(logical_x, logical_y) {
            px = px.clamp(display.phys_bounds.0, max_px);
            py = py.clamp(display.phys_bounds.1, max_py);
        }
        (px, py, display.scale)
    }

    pub fn scale_at_physical(&self, phys_x: f64, phys_y: f64) -> f64 {
        self.display_for_physical(phys_x, phys_y)
            .map(|display| display.scale)
            .unwrap_or(1.0)
    }
}

const MAX_EXPECTED_PHYSICAL_SIZES: usize = 8;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ExpectedPhysicalSizes {
    entries: Vec<(u32, u32)>,
}

impl ExpectedPhysicalSizes {
    pub fn record(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        if let Some(pos) = self.entries.iter().position(|&item| item == (width, height)) {
            self.entries.remove(pos);
        }
        if self.entries.len() >= MAX_EXPECTED_PHYSICAL_SIZES {
            self.entries.remove(0);
        }
        self.entries.push((width, height));
    }

    pub fn consume_matching(&mut self, phys_width: u32, phys_height: u32) -> bool {
        if let Some(pos) = self
            .entries
            .iter()
            .position(|&(ew, eh)| phys_width.abs_diff(ew) <= 1 && phys_height.abs_diff(eh) <= 1)
        {
            self.entries.remove(pos);
            return true;
        }
        false
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub fn physical_size_for_scale(logical_size: (f64, f64), window_scale: f64) -> (u32, u32) {
    let scale = sanitize_scale(window_scale);
    (
        (logical_size.0 * scale).round().max(1.0) as u32,
        (logical_size.1 * scale).round().max(1.0) as u32,
    )
}

pub fn logical_size_from_physical(phys_width: u32, phys_height: u32, window_scale: f64) -> (f64, f64) {
    let scale = sanitize_scale(window_scale);
    (f64::from(phys_width) / scale, f64::from(phys_height) / scale)
}

pub fn plan_window_bounds_for_scale(
    space: &DisplaySpace,
    logical_pos: (f64, f64),
    logical_size: (f64, f64),
    window_scale: f64,
) -> PhysicalBounds {
    let (px, py, _) = space.logical_to_physical(logical_pos.0, logical_pos.1);
    let (width, height) = physical_size_for_scale(logical_size, window_scale);
    PhysicalBounds { x: px, y: py, width, height }
}

pub fn plan_window_move_preserving_size(
    space: &DisplaySpace,
    current_phys: PhysicalBounds,
    next_pos: (f64, f64),
) -> PhysicalBounds {
    let (px, py, _) = space.logical_to_physical(next_pos.0, next_pos.1);
    PhysicalBounds {
        x: px,
        y: py,
        width: current_phys.width.max(1),
        height: current_phys.height.max(1),
    }
}

pub fn plan_window_bounds_update(
    space: &DisplaySpace,
    current_phys: PhysicalBounds,
    window_scale: f64,
    next_pos: Option<(f64, f64)>,
    next_size: Option<(f64, f64)>,
    stored_logical_size: (f64, f64),
) -> Option<PhysicalBounds> {
    if next_pos.is_none() && next_size.is_none() {
        return None;
    }
    let logical_size = next_size.unwrap_or(stored_logical_size);
    let (width, height) = physical_size_for_scale(logical_size, window_scale);
    let (x, y) = match next_pos {
        Some((lx, ly)) => {
            let (px, py, _) = space.logical_to_physical(lx, ly);
            (px, py)
        }
        None => (current_phys.x, current_phys.y),
    };
    Some(PhysicalBounds { x, y, width, height })
}

pub fn resolve_resized_logical_size(
    resizable: bool,
    ignore_system_resize: bool,
    stored_logical_size: (f64, f64),
    phys_width: u32,
    phys_height: u32,
    window_scale: f64,
) -> Option<(f64, f64)> {
    if !resizable || ignore_system_resize || phys_width == 0 || phys_height == 0 {
        return None;
    }
    let (expected_w, expected_h) = physical_size_for_scale(stored_logical_size, window_scale);
    if phys_width.abs_diff(expected_w) <= 1 && phys_height.abs_diff(expected_h) <= 1 {
        return None;
    }
    Some(logical_size_from_physical(phys_width, phys_height, window_scale))
}

pub fn classify_window_resize(
    expected: &mut ExpectedPhysicalSizes,
    resizable: bool,
    stored_logical_size: (f64, f64),
    phys_width: u32,
    phys_height: u32,
    window_scale: f64,
) -> Option<(f64, f64)> {
    let matched_expected = expected.consume_matching(phys_width, phys_height);
    let resolved = resolve_resized_logical_size(
        resizable,
        matched_expected,
        stored_logical_size,
        phys_width,
        phys_height,
        window_scale,
    );
    if resolved.is_some() {
        expected.clear();
    }
    resolved
}
