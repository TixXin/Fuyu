use std::collections::VecDeque;

use super::hit_test::DisplayWorkArea;

const EDGE_TOLERANCE: i32 = 2;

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

fn phys_center_distance_sq(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> f64 {
    let acx = f64::from(a.0) + f64::from(a.2.max(1)) * 0.5;
    let acy = f64::from(a.1) + f64::from(a.3.max(1)) * 0.5;
    let bcx = f64::from(b.0) + f64::from(b.2.max(1)) * 0.5;
    let bcy = f64::from(b.1) + f64::from(b.3.max(1)) * 0.5;
    let dx = acx - bcx;
    let dy = acy - bcy;
    dx * dx + dy * dy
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

        let mut placed: Vec<Option<(f64, f64)>> = vec![None; monitors.len()];
        let root_scale = scales[root_idx];
        placed[root_idx] = Some((
            f64::from(monitors[root_idx].bounds.0) / root_scale,
            f64::from(monitors[root_idx].bounds.1) / root_scale,
        ));
        let mut queue = VecDeque::new();
        queue.push_back(root_idx);

        loop {
            while let Some(anchor_idx) = queue.pop_front() {
                let Some(anchor_pos) = placed[anchor_idx] else {
                    continue;
                };
                for idx in 0..monitors.len() {
                    if placed[idx].is_some() {
                        continue;
                    }
                    if let Some(pos) = try_place_adjacent(
                        &monitors[anchor_idx],
                        scales[anchor_idx],
                        anchor_pos,
                        &monitors[idx],
                        scales[idx],
                    ) {
                        placed[idx] = Some(pos);
                        queue.push_back(idx);
                    }
                }
            }
            let Some(next_idx) = placed.iter().position(Option::is_none) else {
                break;
            };
            let anchor_idx = (0..monitors.len())
                .filter(|&idx| placed[idx].is_some())
                .min_by(|&a, &b| {
                    phys_center_distance_sq(monitors[a].bounds, monitors[next_idx].bounds)
                        .total_cmp(&phys_center_distance_sq(monitors[b].bounds, monitors[next_idx].bounds))
                })
                .unwrap_or(root_idx);
            let anchor_pos = placed[anchor_idx].unwrap_or((0.0, 0.0));
            let anchor_scale = scales[anchor_idx];
            let (ax, ay, _, _) = monitors[anchor_idx].bounds;
            let (bx, by, _, _) = monitors[next_idx].bounds;
            placed[next_idx] = Some((
                anchor_pos.0 + f64::from(bx - ax) / anchor_scale,
                anchor_pos.1 + f64::from(by - ay) / anchor_scale,
            ));
            queue.push_back(next_idx);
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

    fn display_for_logical(&self, logical_x: f64, logical_y: f64) -> Option<&MappedDisplay> {
        self.displays
            .iter()
            .find(|display| {
                logical_x >= display.logical_x
                    && logical_x < display.logical_x + display.logical_width
                    && logical_y >= display.logical_y
                    && logical_y < display.logical_y + display.logical_height
            })
            .or_else(|| {
                self.displays.iter().min_by(|a, b| {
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
            })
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

    pub fn logical_to_physical(&self, logical_x: f64, logical_y: f64) -> (i32, i32, f64) {
        let Some(display) = self.display_for_logical(logical_x, logical_y) else {
            return (logical_x.round() as i32, logical_y.round() as i32, 1.0);
        };
        let px = display.phys_bounds.0 + ((logical_x - display.logical_x) * display.scale).round() as i32;
        let py = display.phys_bounds.1 + ((logical_y - display.logical_y) * display.scale).round() as i32;
        (px, py, display.scale)
    }

    pub fn scale_at_physical(&self, phys_x: f64, phys_y: f64) -> f64 {
        self.display_for_physical(phys_x, phys_y)
            .map(|display| display.scale)
            .unwrap_or(1.0)
    }

    pub fn dominant_scale_for_logical_rect(&self, x: f64, y: f64, width: f64, height: f64) -> f64 {
        let w = width.max(1.0);
        let h = height.max(1.0);
        let right = x + w;
        let bottom = y + h;
        let mut best_area = 0.0;
        let mut best_scale = None;
        for display in &self.displays {
            let ox = (right.min(display.logical_x + display.logical_width) - x.max(display.logical_x)).max(0.0);
            let oy = (bottom.min(display.logical_y + display.logical_height) - y.max(display.logical_y)).max(0.0);
            let area = ox * oy;
            if area > best_area {
                best_area = area;
                best_scale = Some(display.scale);
            }
        }
        best_scale.unwrap_or_else(|| self.logical_to_physical(x + w * 0.5, y + h * 0.5).2)
    }

    pub fn logical_rect_to_physical(&self, x: f64, y: f64, width: f64, height: f64) -> PhysicalBounds {
        let (px, py, _) = self.logical_to_physical(x, y);
        let scale = self.dominant_scale_for_logical_rect(x, y, width, height);
        PhysicalBounds {
            x: px,
            y: py,
            width: (width * scale).round().max(1.0) as u32,
            height: (height * scale).round().max(1.0) as u32,
        }
    }
}

pub fn plan_window_bounds_update(
    space: &DisplaySpace,
    current_phys: PhysicalBounds,
    current_scale: f64,
    next_pos: Option<(f64, f64)>,
    next_size: Option<(f64, f64)>,
    effective_logical_size: (f64, f64),
) -> Option<PhysicalBounds> {
    if next_pos.is_none() && next_size.is_none() {
        return None;
    }
    let cur_scale = sanitize_scale(current_scale);
    if let Some((lx, ly)) = next_pos {
        let (w, h) = next_size.unwrap_or(effective_logical_size);
        let (px, py, _) = space.logical_to_physical(lx, ly);
        let target_scale = space.dominant_scale_for_logical_rect(lx, ly, w, h);
        let (width, height) = if next_size.is_none() && (target_scale - cur_scale).abs() < 1e-6 {
            (current_phys.width, current_phys.height)
        } else {
            ((w * target_scale).round().max(1.0) as u32, (h * target_scale).round().max(1.0) as u32)
        };
        return Some(PhysicalBounds { x: px, y: py, width, height });
    }
    let (w, h) = next_size?;
    Some(PhysicalBounds {
        x: current_phys.x,
        y: current_phys.y,
        width: (w * cur_scale).round().max(1.0) as u32,
        height: (h * cur_scale).round().max(1.0) as u32,
    })
}
