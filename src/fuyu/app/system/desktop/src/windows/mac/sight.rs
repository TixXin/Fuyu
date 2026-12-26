use std::collections::{HashMap, HashSet};

use fuyu_system_desktop::windows::{Bounds, Window};

const SMALLEST_SIDE_IN_SIGHT: i32 = 8;
const SMALLEST_SIDE_AWAY: i32 = 100;
const NEVER_PLACED_SIDE: i32 = 500;

pub(super) struct Found {
    pub window: Window,
    pub layer: i64,
    pub alpha: f64,
}

pub(super) struct Known {
    pub title: Option<String>,
    pub minimized: bool,
}

pub(super) fn in_sight(every: Vec<Found>) -> Vec<Window> {
    every
        .into_iter()
        .filter(|found| {
            let bounds = found.window.bounds;
            found.layer == 0
                && found.alpha > 0.0
                && bounds.width >= SMALLEST_SIDE_IN_SIGHT
                && bounds.height >= SMALLEST_SIDE_IN_SIGHT
        })
        .map(|found| found.window)
        .collect()
}

fn never_placed(bounds: Bounds) -> bool {
    bounds.x == 0 && bounds.width == NEVER_PLACED_SIDE && bounds.height == NEVER_PLACED_SIDE
}

fn looks_real(found: &Found) -> bool {
    let bounds = found.window.bounds;
    found.layer == 0
        && found.alpha > 0.0
        && bounds.width >= SMALLEST_SIDE_AWAY
        && bounds.height >= SMALLEST_SIDE_AWAY
        && !never_placed(bounds)
}

pub(super) fn out_of_sight(
    seen: &[Window],
    every: Vec<Found>,
    mut ordinary: impl FnMut(u32) -> bool,
) -> Vec<Window> {
    let seen: HashSet<u64> = seen.iter().map(|window| window.id).collect();
    every
        .into_iter()
        .filter(|found| !seen.contains(&found.window.id) && looks_real(found))
        .map(|found| found.window)
        .filter(|window| ordinary(window.pid))
        .collect()
}

pub(super) fn in_order(
    mut seen: Vec<Window>,
    unseen: Vec<Window>,
    mut exposed: impl FnMut(u32) -> HashMap<u64, Known>,
) -> Vec<Window> {
    let mut asked: HashMap<u32, HashMap<u64, Known>> = HashMap::new();
    let mut ask = |window: &mut Window| {
        let known = asked
            .entry(window.pid)
            .or_insert_with(|| exposed(window.pid));
        let Some(one) = known.get(&window.id) else {
            return false;
        };
        if window.title.is_empty() {
            window.title = one.title.clone().unwrap_or_default();
        }
        window.minimized = one.minimized;
        true
    };
    for window in seen.iter_mut().filter(|window| window.title.is_empty()) {
        ask(window);
        window.minimized = false;
    }
    let (mut sure, mut unsure) = (Vec::new(), Vec::new());
    for mut window in unseen {
        if ask(&mut window) {
            sure.push(window);
        } else {
            unsure.push(window);
        }
    }
    seen.append(&mut sure);
    seen.append(&mut unsure);
    seen
}
