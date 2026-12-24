use crate::image_annotate::{Cut, Dot, Picture};

pub const SMALLEST: u32 = 4;
pub const LABEL: f32 = 28.0;
const ALIKE: u8 = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickWindow {
    pub id: u64,
    pub bounds: Cut,
    pub parts: Vec<Cut>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grip {
    pub x: i8,
    pub y: i8,
}

impl Grip {
    pub const ALL: [Self; 8] = [Self { x: -1, y: -1 }, Self { x: 0, y: -1 }, Self { x: 1, y: -1 }, Self { x: 1, y: 0 }, Self { x: 1, y: 1 }, Self { x: 0, y: 1 }, Self { x: -1, y: 1 }, Self { x: -1, y: 0 }];

    pub fn place(self, cut: Cut) -> Dot {
        let along = |start: i32, length: u32, side: i8| start as f32 + length as f32 * (f32::from(side) + 1.0) / 2.0;
        Dot::new(along(cut.x, cut.width, self.x), along(cut.y, cut.height, self.y))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Inside,
    Edge(Grip),
}

pub fn selects(cut: Cut) -> bool {
    cut.width >= SMALLEST && cut.height >= SMALLEST
}

fn right(cut: Cut) -> i32 {
    cut.x + cut.width as i32
}

fn bottom(cut: Cut) -> i32 {
    cut.y + cut.height as i32
}

pub fn contains(cut: Cut, at: Dot) -> bool {
    at.x >= cut.x as f32 && at.x < right(cut) as f32 && at.y >= cut.y as f32 && at.y < bottom(cut) as f32
}

pub fn between(a: Dot, b: Dot, bounds: Cut) -> Cut {
    let wide = |value: f32| (value.round() as i32).clamp(0, bounds.width as i32);
    let tall = |value: f32| (value.round() as i32).clamp(0, bounds.height as i32);
    let (left, top) = (wide(a.x.min(b.x)), tall(a.y.min(b.y)));
    let (end, under) = (wide(a.x.max(b.x)), tall(a.y.max(b.y)));
    Cut { x: left, y: top, width: (end - left) as u32, height: (under - top) as u32 }
}

pub fn locked(origin: Dot, to: Dot, ratio: f32, bounds: Cut) -> Cut {
    let (across, down) = (to.x - origin.x, to.y - origin.y);
    let (rightward, downward) = (across >= 0.0, down >= 0.0);
    let wide = if rightward { bounds.width as f32 - origin.x } else { origin.x };
    let tall = if downward { bounds.height as f32 - origin.y } else { origin.y };
    let width = across.abs().max(down.abs() * ratio).min(wide.min(tall * ratio)).max(0.0);
    let height = width / ratio;
    let end = Dot::new(origin.x + if rightward { width } else { -width }, origin.y + if downward { height } else { -height });
    between(origin, end, bounds)
}

pub fn resized(cut: Cut, grip: Grip, to: Dot, keep_shape: bool, bounds: Cut) -> Cut {
    if keep_shape && grip.x != 0 && grip.y != 0 && cut.width > 0 && cut.height > 0 {
        let anchor = Grip { x: -grip.x, y: -grip.y }.place(cut);
        return locked(anchor, to, cut.width as f32 / cut.height as f32, bounds);
    }
    let left = if grip.x < 0 { to.x } else { cut.x as f32 };
    let end = if grip.x > 0 { to.x } else { right(cut) as f32 };
    let top = if grip.y < 0 { to.y } else { cut.y as f32 };
    let under = if grip.y > 0 { to.y } else { bottom(cut) as f32 };
    between(Dot::new(left, top), Dot::new(end, under), bounds)
}

pub fn moved(cut: Cut, across: f32, down: f32, bounds: Cut) -> Cut {
    let x = (cut.x as f32 + across).round() as i32;
    let y = (cut.y as f32 + down).round() as i32;
    Cut { x: x.clamp(0, (bounds.width - cut.width) as i32), y: y.clamp(0, (bounds.height - cut.height) as i32), ..cut }
}

pub fn sized(cut: Cut, width: u32, height: u32, bounds: Cut) -> Cut {
    let width = width.clamp(SMALLEST.min(bounds.width), bounds.width);
    let height = height.clamp(SMALLEST.min(bounds.height), bounds.height);
    Cut { x: cut.x.clamp(0, (bounds.width - width) as i32), y: cut.y.clamp(0, (bounds.height - height) as i32), width, height }
}

pub fn read_size(text: &str) -> Option<(u32, u32)> {
    let mut numbers = text.split(|letter: char| !letter.is_ascii_digit()).filter(|part| !part.is_empty()).map(str::parse::<u32>);
    match (numbers.next(), numbers.next(), numbers.next()) {
        (Some(Ok(width)), Some(Ok(height)), None) if width > 0 && height > 0 => Some((width, height)),
        _ => None,
    }
}

pub fn hit(cut: Cut, at: Dot, reach: f32) -> Option<Hit> {
    let (left, top, end, under) = (cut.x as f32, cut.y as f32, right(cut) as f32, bottom(cut) as f32);
    if at.x < left - reach || at.x > end + reach || at.y < top - reach || at.y > under + reach {
        return None;
    }
    let side = |value: f32, low: f32, high: f32| {
        if (value - low).abs() <= reach {
            -1
        } else if (value - high).abs() <= reach {
            1
        } else {
            0
        }
    };
    let grip = Grip { x: side(at.x, left, end), y: side(at.y, top, under) };
    if grip.x != 0 || grip.y != 0 {
        return Some(Hit::Edge(grip));
    }
    contains(cut, at).then_some(Hit::Inside)
}

fn area(cut: Cut) -> u64 {
    u64::from(cut.width) * u64::from(cut.height)
}

pub fn layers(windows: &[PickWindow], at: Dot, bounds: Cut) -> Vec<Cut> {
    let mut found: Vec<Cut> = windows
        .iter()
        .find(|window| contains(window.bounds, at))
        .map(|window| window.parts.iter().copied().filter(|part| contains(*part, at)).chain([window.bounds]).filter_map(|cut| cut.overlap(bounds)).collect())
        .unwrap_or_default();
    found.sort_by_key(|cut| area(*cut));
    found.push(bounds);
    found.dedup();
    found
}

pub fn window_of(windows: &[PickWindow], selection: Cut, bounds: Cut) -> Option<u64> {
    windows.iter().find(|window| window.bounds.overlap(bounds) == Some(selection)).map(|window| window.id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edges {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

fn alike(a: u32, b: u32) -> bool {
    a.to_be_bytes().into_iter().zip(b.to_be_bytes()).all(|(a, b)| a.abs_diff(b) <= ALIKE)
}

pub fn edges(picture: &Picture, x: u32, y: u32) -> Option<Edges> {
    let color = |x: u32, y: u32| picture.color_at(x as i32, y as i32);
    let origin = color(x, y)?;
    let same = |x: u32, y: u32| color(x, y).is_some_and(|color| alike(color, origin));
    let mut found = Edges { left: x, right: x + 1, top: y, bottom: y + 1 };
    while found.left > 0 && same(found.left - 1, y) {
        found.left -= 1;
    }
    while same(found.right, y) {
        found.right += 1;
    }
    while found.top > 0 && same(x, found.top - 1) {
        found.top -= 1;
    }
    while same(x, found.bottom) {
        found.bottom += 1;
    }
    Some(found)
}

pub fn beside(pointer: (f32, f32), size: (f32, f32), view: (f32, f32), gap: f32) -> (f32, f32) {
    let place = |at: f32, length: f32, room: f32| if at + gap + length > room { at - gap - length } else { at + gap };
    (place(pointer.0, size.0, view.0).max(0.0), place(pointer.1, size.1, view.1).max(0.0))
}

pub fn bar_place(area: (f32, f32, f32, f32), bar: (f32, f32), view: (f32, f32), gap: f32) -> (f32, f32) {
    let (x, y, width, height) = area;
    let across = (x + width - bar.0).min(view.0 - bar.0 - gap).max(gap);
    let under = y + height + gap;
    let over = y - LABEL - gap - bar.1;
    let down = if under + bar.1 + gap <= view.1 {
        under
    } else if over >= gap {
        over
    } else {
        (y + height - gap - bar.1).max(gap)
    };
    (across, down)
}
