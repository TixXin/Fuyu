use super::{guards::RefTarget, Bounds, NativeNode, NativeWindow};

const MIN_SLACK: f64 = 4.0;

pub fn locate<T>(root: T, path: &[u32], children: impl Fn(&T) -> Vec<T>) -> Option<T> {
    let mut current = root;
    for index in path {
        current = children(&current).into_iter().nth(*index as usize)?;
    }
    Some(current)
}

fn has_area(bounds: &Bounds) -> bool {
    bounds.width > 0.0 && bounds.height > 0.0
}

fn centre(bounds: &Bounds, origin: (f64, f64)) -> (f64, f64) {
    (bounds.x - origin.0 + bounds.width / 2.0, bounds.y - origin.1 + bounds.height / 2.0)
}

fn same_place<Id>(target: &RefTarget<Id>, window: &NativeWindow, current: &Bounds) -> bool {
    if !has_area(&target.bounds) {
        return true;
    }
    if !has_area(current) {
        return false;
    }
    let (was_x, was_y) = centre(&target.bounds, target.origin);
    let (now_x, now_y) = centre(current, (window.bounds.x, window.bounds.y));
    (was_x - now_x).abs() <= (target.bounds.width / 4.0).max(MIN_SLACK)
        && (was_y - now_y).abs() <= (target.bounds.height / 4.0).max(MIN_SLACK)
}

pub fn same_element<T: PartialEq>(was: Option<&T>, now: Option<&T>) -> bool {
    match (was, now) {
        (Some(was), Some(now)) => was == now,
        (Some(_), None) => false,
        (None, _) => true,
    }
}

pub fn still_matches<Id: PartialEq>(target: &RefTarget<Id>, window: &NativeWindow, current: &NativeNode<Id>) -> bool {
    current.role == target.role
        && current.name.trim() == target.name.trim()
        && same_place(target, window, &current.bounds)
        && same_element(target.identity.as_ref(), current.identity.as_ref())
}

#[cfg(test)]
#[path = "matching_tests.rs"]
mod tests;
