use std::{collections::HashMap, rc::{Rc, Weak}};

use gpui::{App, Global, Pixels, Point, Window};

use crate::control::Press;

type Read = dyn Fn(&mut Window, &mut App);

#[derive(Default)]
struct Readers(HashMap<(i32, i32), Weak<Read>>);

impl Global for Readers {}

fn key(at: Point<Pixels>) -> (i32, i32) {
    (f32::from(at.x).round() as i32, f32::from(at.y).round() as i32)
}

pub(super) fn note(at: Point<Pixels>, read: &Press, cx: &mut App) {
    if cx.has_global::<Readers>() {
        cx.global_mut::<Readers>().0.insert(key(at), Rc::downgrade(read));
    }
}

pub fn track_reader_presses(cx: &mut App) {
    cx.set_global(Readers::default());
}

pub fn trigger_reader_press(at: Point<Pixels>, cx: &App) -> Option<Press> {
    let (x, y) = key(at);
    let held = cx.try_global::<Readers>()?;
    (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
        .find_map(|near| held.0.get(&near).and_then(Weak::upgrade))
}
