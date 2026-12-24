use gpui::{Bounds, Pixels, Point, point, px, size};

const MOST: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Room {
    pub area: Bounds<Pixels>,
    pub scale: f32,
    pub picture: (f32, f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Look {
    pub zoom: Option<f32>,
    middle: Option<(f32, f32)>,
}

impl Room {
    fn wide(&self) -> (f32, f32) {
        (f32::from(self.area.size.width) * self.scale, f32::from(self.area.size.height) * self.scale)
    }

    pub fn fit(&self) -> f32 {
        let (wide, tall) = self.wide();
        (wide / self.picture.0).min(tall / self.picture.1).clamp(0.001, 1.0)
    }
}

impl Look {
    pub fn zoom(&self, room: &Room) -> f32 {
        self.zoom.unwrap_or_else(|| room.fit())
    }

    fn middle(&self, room: &Room) -> (f32, f32) {
        let zoom = self.zoom(room);
        let ((wide, tall), (across, down)) = (room.wide(), room.picture);
        let held = |at: f32, side: f32, seen: f32| {
            let half = seen / zoom / 2.0;
            if side <= half * 2.0 { side / 2.0 } else { at.clamp(half, side - half) }
        };
        let (x, y) = self.middle.unwrap_or((across / 2.0, down / 2.0));
        (held(x, across, wide), held(y, down, tall))
    }

    pub fn place(&self, room: &Room) -> Bounds<Pixels> {
        let step = self.zoom(room) / room.scale;
        let (x, y) = self.middle(room);
        Bounds::new(room.area.center() - point(px(x * step), px(y * step)), size(px(room.picture.0 * step), px(room.picture.1 * step)))
    }

    pub fn moves(&self, room: &Room) -> bool {
        let place = self.place(room).size;
        place.width > room.area.size.width + px(0.5) || place.height > room.area.size.height + px(0.5)
    }

    pub fn pan(&mut self, by: Point<Pixels>, room: &Room) -> bool {
        let step = self.zoom(room) / room.scale;
        let before = self.middle(room);
        self.middle = Some((before.0 - f32::from(by.x) / step, before.1 - f32::from(by.y) / step));
        let after = self.middle(room);
        self.middle = Some(after);
        (after.0 - before.0).abs() + (after.1 - before.1).abs() > 0.01
    }

    pub fn zoom_to(&mut self, zoom: f32, at: Option<Point<Pixels>>, room: &Room) {
        let fit = room.fit();
        let zoom = if zoom.is_finite() { zoom.clamp(fit, MOST) } else { fit };
        let off = at.map_or_else(Point::default, |at| at - room.area.center());
        let (x, y) = self.middle(room);
        let (old, new) = (self.zoom(room) / room.scale, zoom / room.scale);
        let (dx, dy) = (f32::from(off.x), f32::from(off.y));
        self.middle = Some((x + dx / old - dx / new, y + dy / old - dy / new));
        self.zoom = (zoom > fit * 1.001).then_some(zoom);
        self.middle = self.zoom.map(|_| self.middle(room));
    }

    pub fn zoom_by(&mut self, times: f32, at: Option<Point<Pixels>>, room: &Room) {
        self.zoom_to(self.zoom(room) * times, at, room);
    }

    pub fn turn(&mut self, room: &Room) {
        if self.middle.is_some() {
            let (x, y) = self.middle(room);
            self.middle = Some((room.picture.1 - y, x));
        }
    }
}

pub(super) fn turned_size(size: (f32, f32), quarter: u8) -> (f32, f32) {
    if quarter % 2 == 1 { (size.1, size.0) } else { size }
}

pub(super) fn turned_box(place: [f32; 4], size: (f32, f32), quarter: u8) -> [f32; 4] {
    let [x, y, wide, tall] = place;
    match quarter % 4 {
        1 => [size.1 - y - tall, x, tall, wide],
        2 => [size.0 - x - wide, size.1 - y - tall, wide, tall],
        3 => [y, size.0 - x - wide, tall, wide],
        _ => place,
    }
}

pub(super) fn turned_pixels(from: &[u8], wide: usize, tall: usize, quarter: u8) -> Vec<u8> {
    let pixels = from.as_chunks::<4>().0;
    let mut made = Vec::with_capacity(from.len());
    match quarter % 4 {
        1 => (0..wide).for_each(|x| (0..tall).rev().for_each(|y| made.extend_from_slice(&pixels[y * wide + x]))),
        2 => pixels.iter().rev().for_each(|pixel| made.extend_from_slice(pixel)),
        3 => (0..wide).rev().for_each(|x| (0..tall).for_each(|y| made.extend_from_slice(&pixels[y * wide + x]))),
        _ => made.extend_from_slice(from),
    }
    made
}
