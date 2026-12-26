use std::collections::BTreeMap;

use crate::days::{KEEP_DAILY_DAYS, day_key_from_days, parse_day_key};

pub const WATER_GOALS: [u32; 4] = [8, 10, 12, 6];
pub const DEFAULT_WATER_GOAL: u32 = 8;
pub const MAX_CUPS: u32 = 20;
pub const MAX_HABITS: usize = 4;
pub const HABIT_NAME_MAX: usize = 16;
pub const NOTE_MAX: usize = 2000;

pub fn clean_water_goal(goal: u32) -> u32 {
    if WATER_GOALS.contains(&goal) {
        goal
    } else {
        DEFAULT_WATER_GOAL
    }
}

pub fn next_water_goal(current: u32) -> u32 {
    let at = WATER_GOALS
        .iter()
        .position(|goal| *goal == current)
        .unwrap_or(0);
    WATER_GOALS[(at + 1) % WATER_GOALS.len()]
}

pub fn truncate_chars(text: &str, max: usize) -> (String, bool) {
    let mut chars = text.chars();
    let kept: String = chars.by_ref().take(max).collect();
    let truncated = chars.next().is_some();
    (kept, truncated)
}

pub fn without_habit(days: &mut BTreeMap<String, Vec<u8>>, removed: u8) {
    for done in days.values_mut() {
        *done = done
            .iter()
            .copied()
            .filter(|at| *at != removed)
            .map(|at| if at > removed { at - 1 } else { at })
            .collect();
        done.sort_unstable();
        done.dedup();
    }
    days.retain(|_, done| !done.is_empty());
}

pub fn toggle_habit_in_map(days: &mut BTreeMap<String, Vec<u8>>, day: &str, habit: u8) {
    let mut list = days.get(day).cloned().unwrap_or_default();
    if let Some(pos) = list.iter().position(|at| *at == habit) {
        list.remove(pos);
    } else {
        list.push(habit);
        list.sort_unstable();
        list.dedup();
    }
    if list.is_empty() {
        days.remove(day);
    } else {
        days.insert(day.to_owned(), list);
    }
}

pub fn add_cup_in_map(water: &mut BTreeMap<String, u32>, day: &str, delta: i32) {
    let current = water.get(day).copied().unwrap_or(0) as i32;
    let next = (current + delta).clamp(0, MAX_CUPS as i32) as u32;
    if next == 0 {
        water.remove(day);
    } else {
        water.insert(day.to_owned(), next);
    }
}

pub fn prune_recent<T>(days: &mut BTreeMap<String, T>, today_days: i64) {
    let oldest = day_key_from_days(today_days - KEEP_DAILY_DAYS);
    days.retain(|day, _| parse_day_key(day).is_some() && day.as_str() >= oldest.as_str());
}
