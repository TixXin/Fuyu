use app_system_base::{Error, Result};
use fuyu_system_capture::{
    pick::{Chosen, Open},
    screen::{Display, Rect},
};

use crate::screen::{Picture, Screens, overlap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: u64,
    pub bounds: Rect,
    pub parts: Vec<Rect>,
}

#[derive(Debug)]
pub struct Frozen {
    pub screen: u64,
    pub display: Display,
    pub picture: Picture,
    pub windows: Vec<Found>,
    pub chosen: Option<Rect>,
}

pub(super) struct Taken {
    pub screens: Vec<Frozen>,
    pub outlines: Vec<(String, Rect)>,
}

pub(super) fn freeze(screens: &Screens, open: &Open) -> Result<Taken> {
    let displays = screens.displays()?.displays;
    let area = match open.chosen {
        Some(Chosen::Area(area)) => Some(area),
        Some(Chosen::PointerDisplay) | None => None,
    };
    let holder = area.and_then(|area| {
        let shared = |display: &Display| overlap(area, display.bounds).map_or(0, |shared| i64::from(shared.width) * i64::from(shared.height));
        displays.iter().filter(|display| shared(display) > 0).max_by_key(|display| shared(display)).map(|display| display.id.clone())
    });
    let outlines = screens.outlines().unwrap_or_default();
    let mut failed = None;
    let mut taken = Vec::new();
    let pictures = screens.take_each(&displays);
    for ((screen, display), picture) in (1..).zip(displays).zip(pictures) {
        match picture {
            Ok(picture) => {
                let ratio = ratio(&picture, display.bounds);
                let windows = found(&outlines, &[], display.bounds, ratio);
                let chosen = area.filter(|_| holder.as_ref() == Some(&display.id)).and_then(|area| local(area, display.bounds, ratio));
                taken.push(Frozen { screen, display, picture, windows, chosen });
            }
            Err(error) => failed = Some(error),
        }
    }
    if taken.is_empty() {
        return Err(failed.unwrap_or_else(|| Error::failed("there is no display to take a picture of")));
    }
    Ok(Taken { screens: taken, outlines })
}

pub(super) fn ratio(picture: &Picture, bounds: Rect) -> f64 {
    if bounds.width > 0 { f64::from(picture.width) / f64::from(bounds.width) } else { 1.0 }
}

fn scaled(rect: Rect, ratio: f64) -> Rect {
    let at = |value: i32| (f64::from(value) * ratio).round() as i32;
    Rect { x: at(rect.x), y: at(rect.y), width: at(rect.width), height: at(rect.height) }
}

fn local(area: Rect, bounds: Rect, ratio: f64) -> Option<Rect> {
    let shared = overlap(area, bounds)?;
    Some(scaled(Rect { x: shared.x - bounds.x, y: shared.y - bounds.y, ..shared }, ratio))
}

pub(super) fn desktop(area: Rect, bounds: Rect, ratio: f64) -> Rect {
    let back = scaled(area, 1.0 / ratio);
    Rect { x: bounds.x + back.x, y: bounds.y + back.y, ..back }
}

pub(super) fn found(outlines: &[(String, Rect)], parts: &[Vec<Rect>], bounds: Rect, ratio: f64) -> Vec<Found> {
    let none = Vec::new();
    (0..)
        .zip(outlines)
        .filter_map(|(id, (_, window))| {
            let shown = local(*window, bounds, ratio)?;
            let inside = parts.get(id as usize).unwrap_or(&none);
            let parts = inside.iter().filter_map(|part| local(*part, bounds, ratio)).collect();
            Some(Found { id, bounds: shown, parts })
        })
        .collect()
}

pub(super) fn inside(area: Rect, picked: Rect) -> Option<Rect> {
    let whole = Rect { x: 0, y: 0, width: picked.width, height: picked.height };
    let shared = overlap(area, whole)?;
    Some(Rect { x: picked.x + shared.x, y: picked.y + shared.y, ..shared })
}

#[cfg(test)]
mod tests;
