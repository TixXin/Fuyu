use std::collections::HashSet;

use crate::{
    rules::{
        browsers::{file_name, is_browser},
        focus::{Reason, may_get_it_back},
    },
    screen::{Pixels, Point},
    shape::{Outline, covers},
};

const MAC_BROWSERS: [&str; 17] = [
    "chromium",
    "floorp",
    "waterfox",
    "librewolf",
    "thorium",
    "yandex",
    "qqbrowser",
    "quark",
    "orion",
    "duckduckgo",
    "tor browser",
    "min",
    "sigmaos",
    "sidekick",
    "wavebox",
    "dia",
    "comet",
];
const NEVER_BROWSERS: [&str; 2] = ["doubao", "doubao.exe"];
const HELPER_BUNDLE: &str = "/contents/frameworks/";

fn whole(value: f64) -> i32 {
    value.round() as i32
}

pub(crate) fn from_cocoa_rect(x: f64, y: f64, width: f64, height: f64, ground: f64) -> Pixels {
    Pixels::new(whole(x), whole(ground - y - height), whole(width), whole(height))
}

pub(crate) fn to_cocoa_rect(area: Pixels, ground: f64) -> (f64, f64, f64, f64) {
    (f64::from(area.left), ground - f64::from(area.bottom), f64::from(area.width()), f64::from(area.height()))
}

pub(crate) fn back_over_its_screen(frame: Pixels, screens: &[Pixels]) -> Option<Pixels> {
    if screens.contains(&frame) {
        return None;
    }
    let pushed_down = |screen: &&Pixels| {
        (screen.left, screen.width(), screen.height()) == (frame.left, frame.width(), frame.height()) && (screen.top..screen.bottom).contains(&frame.top)
    };
    screens.iter().find(pushed_down).copied()
}

pub(crate) fn from_cocoa_point(x: f64, y: f64, ground: f64) -> Point {
    Point { x: x.floor() as i32, y: (ground - y).floor() as i32 }
}

pub(crate) fn from_quartz_rect(x: f64, y: f64, width: f64, height: f64) -> Pixels {
    Pixels::new(whole(x), whole(y), whole(width), whole(height))
}

pub(crate) fn from_quartz_point(x: f64, y: f64) -> Point {
    Point { x: x.floor() as i32, y: y.floor() as i32 }
}

pub(crate) fn notch_from_areas(
    area_top: i32,
    safe_top: f64,
    left_x: f64,
    left_width: f64,
    right_x: f64,
    right_width: f64,
    aux_height: f64,
) -> Option<Pixels> {
    if ![safe_top, left_x, left_width, right_x, right_width, aux_height].into_iter().all(f64::is_finite) {
        return None;
    }
    let deep = safe_top.max(aux_height);
    if deep <= 0.0 || left_width <= 0.0 || right_width <= 0.0 {
        return None;
    }
    let from = left_x + left_width;
    if right_x <= from {
        return None;
    }
    let left = from.floor() as i32;
    let right = right_x.ceil() as i32;
    let height = deep.ceil() as i32;
    (right > left && height > 0).then(|| Pixels::new(left, area_top, right - left, height))
}

pub(crate) fn wants_pointer_ears(alive: bool, visible: bool, has_outlines: bool) -> bool {
    alive && visible && has_outlines
}

pub(crate) fn should_ignore_pointer(
    visible: bool,
    through: bool,
    outlines: Option<&[Outline]>,
    frame: Pixels,
    cursor: Option<Point>,
    was_ignoring: Option<bool>,
    pressed_here: bool,
) -> Option<bool> {
    if !visible {
        return None;
    }
    let on_shape = |at: Point| match outlines {
        Some(shapes) => frame.contains(at) && covers(shapes, Point { x: at.x.saturating_sub(frame.left), y: at.y.saturating_sub(frame.top) }),
        None => true,
    };
    let ignore = through || (outlines.is_some() && !cursor.is_some_and(on_shape));
    let dragging_out = ignore && was_ignoring == Some(false) && !through && pressed_here;
    (was_ignoring != Some(ignore) && !dragging_out).then_some(ignore)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeftButton {
    Pressed,
    Dragged,
    Up,
    Untold,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sight<'a> {
    pub(crate) visible: bool,
    pub(crate) through: bool,
    pub(crate) outlines: Option<&'a [Outline]>,
    pub(crate) frame: Pixels,
    pub(crate) cursor: Option<Point>,
    pub(crate) left_down: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Catch {
    ignoring: Option<bool>,
    pressed_here: bool,
    was_on_it: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caught {
    pub(crate) ignore: Option<bool>,
    pub(crate) turned: bool,
}

impl Catch {
    pub(crate) fn lets_go(&self) -> bool {
        self.ignoring == Some(true)
    }

    pub(crate) fn forget(&mut self) {
        self.ignoring = None;
    }

    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn hear(&mut self, button: LeftButton, ours: bool) {
        self.pressed_here = match button {
            LeftButton::Pressed => ours,
            LeftButton::Dragged => self.pressed_here && ours,
            LeftButton::Up => false,
            LeftButton::Untold => self.pressed_here,
        };
    }

    pub(crate) fn look(&mut self, sight: Sight) -> Caught {
        let held = self.pressed_here && sight.left_down;
        let ignore = should_ignore_pointer(sight.visible, sight.through, sight.outlines, sight.frame, sight.cursor, self.ignoring, held);
        self.ignoring = ignore.or(self.ignoring);
        let shaped = sight.visible && sight.outlines.is_some();
        let came = shaped && self.ignoring == Some(false) && !self.was_on_it;
        let left = shaped && self.lets_go() && self.was_on_it && !sight.through && !sight.left_down;
        self.was_on_it = came || (self.was_on_it && !left);
        Caught { ignore, turned: left || (came && !sight.left_down) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TopmostPlan {
    pub(crate) level: isize,
    pub(crate) pin_space: bool,
    pub(crate) restore_frame: Option<Pixels>,
    pub(crate) order_front: bool,
    pub(crate) order_back: bool,
}

pub(crate) fn plan_topmost(on: bool, visible: bool, is_island: bool, base_level: isize, remembered: Option<Pixels>) -> TopmostPlan {
    TopmostPlan {
        level: if on { base_level } else { 0 },
        pin_space: on && is_island,
        restore_frame: (on && is_island).then_some(remembered).flatten(),
        order_front: on && visible,
        order_back: !on && visible && is_island,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FocusContext {
    pub(crate) is_key: bool,
    pub(crate) app_active: bool,
    pub(crate) other_fuyu_key: bool,
    pub(crate) own_window_waits: bool,
    pub(crate) still_holds_asked: bool,
    pub(crate) why: Reason,
    pub(crate) front_pid: Option<isize>,
    pub(crate) target_pid: Option<isize>,
    pub(crate) target_alive: bool,
    pub(crate) target_visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusReturn {
    Keep,
    ResignOnly,
    OwnWindow,
    Activate { pid: i32, resign: bool },
    DeactivateSelf { resign: bool },
}

pub(crate) fn plan_focus_return(context: FocusContext) -> FocusReturn {
    if context.why == Reason::Hover && context.still_holds_asked {
        return FocusReturn::Keep;
    }
    if context.other_fuyu_key && !context.is_key {
        return FocusReturn::Keep;
    }
    if !context.is_key && !context.app_active {
        return FocusReturn::Keep;
    }
    if context.front_pid.is_some() && context.front_pid != context.target_pid {
        return if context.is_key { FocusReturn::ResignOnly } else { FocusReturn::Keep };
    }
    if context.own_window_waits && context.app_active {
        return FocusReturn::OwnWindow;
    }
    let pid = context.target_pid.and_then(|pid| i32::try_from(pid).ok()).filter(|&pid| pid > 0);
    if let Some(pid) = pid
        && may_get_it_back(context.target_alive, context.target_visible, false)
    {
        return FocusReturn::Activate { pid, resign: context.is_key };
    }
    if context.app_active {
        FocusReturn::DeactivateSelf { resign: context.is_key }
    } else if context.is_key {
        FocusReturn::ResignOnly
    } else {
        FocusReturn::Keep
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyHolder {
    Nobody,
    Panel,
    Window,
}

pub(crate) fn nobody_types_in_fuyu(before_closing: KeyHolder, after_closing: KeyHolder) -> bool {
    match after_closing {
        KeyHolder::Nobody => true,
        KeyHolder::Panel => before_closing != KeyHolder::Panel,
        KeyHolder::Window => false,
    }
}

fn strip_app_suffix(part: &str) -> Option<&str> {
    let cut = part.len().checked_sub(4)?;
    (cut > 0 && part.get(cut..)?.eq_ignore_ascii_case(".app")).then_some(&part[..cut])
}

pub(crate) fn bundle_stem(path: &str) -> Option<&str> {
    let trimmed = path.trim().trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).find_map(strip_app_suffix)
}

fn is_wrapper(path: &str) -> bool {
    let normalized = path.replace('\\', "/").to_ascii_lowercase();
    if normalized.contains(HELPER_BUNDLE) || normalized.contains("/application/app/") {
        return true;
    }
    let bare = file_name(path);
    let stem = bundle_stem(path).unwrap_or_default();
    NEVER_BROWSERS.iter().any(|never| never.eq_ignore_ascii_case(bare) || never.eq_ignore_ascii_case(stem))
}

pub(crate) fn is_mac_browser(path: &str) -> bool {
    if is_wrapper(path) {
        return false;
    }
    let none = HashSet::new();
    let known = |name: &str| is_browser(name, &none) || MAC_BROWSERS.iter().any(|browser| browser.eq_ignore_ascii_case(name));
    known(file_name(path)) || bundle_stem(path).is_some_and(known)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlassBox {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) radius: f64,
    pub(crate) all_corners: bool,
}

pub(crate) fn glass_frame(outline: &Outline, room_height: f64, flipped: bool) -> Option<GlassBox> {
    let (left, top, width, height) = (f64::from(outline.left), f64::from(outline.top), f64::from(outline.width), f64::from(outline.height));
    if ![left, top, width, height].into_iter().all(f64::is_finite) || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let tall = if room_height.is_finite() && room_height > 0.0 { room_height } else { height };
    let y = if flipped { top } else { tall - top - height };
    let all_corners = !outline.flush;
    let vertical_limit = if all_corners { height / 2.0 } else { height };
    let shown = if all_corners { &outline.radii[..] } else { &outline.radii[2..] };
    let raw_radius = f64::from(outline.circled(shown.iter().copied().filter(|radius| radius.is_finite()).fold(0.0, f32::max)));
    let radius = raw_radius.clamp(0.0, (width / 2.0).min(vertical_limit));
    Some(GlassBox { x: left, y, width, height, radius, all_corners })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HapticStrength {
    #[default]
    Light,
    Medium,
    Strong,
}

impl HapticStrength {
    #[must_use]
    pub const fn pattern_id(self) -> isize {
        match self {
            Self::Light => 1,
            Self::Medium => 0,
            Self::Strong => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpaceEntry {
    pub id: i64,
    pub user: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplaySpaces {
    pub display: String,
    pub current: i64,
    pub spaces: Vec<SpaceEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpaceDirection {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpaceSwitch {
    pub direction: Option<SpaceDirection>,
    pub desktop: Option<u32>,
    pub desktops: u32,
}

fn space_index(list: &DisplaySpaces, id: i64) -> Option<usize> {
    list.spaces.iter().position(|space| space.id == id)
}

#[must_use]
pub fn switch_between(before: Option<&DisplaySpaces>, after: &DisplaySpaces) -> Option<SpaceSwitch> {
    let before = before?;
    if before.current == after.current {
        return None;
    }
    let direction = space_index(after, before.current)
        .zip(space_index(after, after.current))
        .and_then(|(from, to)| match to.cmp(&from) {
            std::cmp::Ordering::Greater => Some(SpaceDirection::Right),
            std::cmp::Ordering::Less => Some(SpaceDirection::Left),
            std::cmp::Ordering::Equal => None,
        });
    let users: Vec<i64> = after
        .spaces
        .iter()
        .filter(|space| space.user)
        .map(|space| space.id)
        .collect();
    let desktop = users
        .iter()
        .position(|&id| id == after.current)
        .and_then(|index| u32::try_from(index + 1).ok());
    Some(SpaceSwitch {
        direction,
        desktop,
        desktops: u32::try_from(users.len()).unwrap_or(u32::MAX),
    })
}

#[must_use]
pub fn pick_display_spaces<'a>(
    list: &'a [DisplaySpaces],
    display: Option<&str>,
) -> Option<&'a DisplaySpaces> {
    display
        .and_then(|name| {
            list.iter()
                .find(|entry| entry.display == name || entry.display.eq_ignore_ascii_case(name))
        })
        .or_else(|| (list.len() == 1).then(|| &list[0]))
}

#[must_use]
pub fn space_switched(
    before: &[DisplaySpaces],
    after: &[DisplaySpaces],
    display: Option<&str>,
) -> Option<SpaceSwitch> {
    let shown = pick_display_spaces(after, display)?;
    switch_between(pick_display_spaces(before, Some(&shown.display)), shown)
}

#[cfg(test)]
mod tests;
