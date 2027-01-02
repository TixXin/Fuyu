use crate::place::{Area, Edge, Rect};

const GAP: f64 = 8.0;
const MENU_BAR_GAP: f64 = 4.0;
const MENU_BAR_SLACK: i32 = 4;

type Point = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    Mac,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub area: Rect,
    pub work: Rect,
    pub scale: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    After,
}

#[derive(Clone, Copy)]
struct Room {
    from: f64,
    to: f64,
}

impl Room {
    fn inside(work: (f64, f64), gap: f64) -> Self {
        let from = work.0 + gap;
        Self {
            from,
            to: (work.1 - gap).max(from),
        }
    }

    fn holds(self, at: f64, length: f64) -> bool {
        at >= self.from && at + length <= self.to
    }

    fn kept(self, at: f64, length: f64) -> f64 {
        at.min(self.to - length).max(self.from)
    }

    fn beside(self, target: (f64, f64), length: f64, gap: f64, wanted: Side) -> f64 {
        let before = target.0 - gap - length;
        let after = target.1 + gap;
        let (first, second) = match wanted {
            Side::Before => (before, after),
            Side::After => (after, before),
        };
        let turned = !self.holds(first, length) && self.holds(second, length);
        self.kept(if turned { second } else { first }, length)
    }
}

fn middle(rect: Rect) -> Point {
    (rect.left + rect.width / 2, rect.top + rect.height / 2)
}

fn on(displays: &[Display], at: Point) -> Option<Display> {
    let mut found = displays.iter().filter(|display| display.area.contains(at));
    found.next().copied()
}

pub fn display_for(displays: &[Display], target: Option<Rect>, pointer: Point) -> Option<Display> {
    target
        .filter(|target| target.is_usable())
        .and_then(|target| on(displays, middle(target)))
        .or_else(|| on(displays, pointer))
        .or_else(|| displays.first().copied())
}

pub fn icon_in_points(icon: Rect, scale: f64) -> Option<Rect> {
    if !icon.is_usable() || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let part = |length: i32| (f64::from(length) / scale).round() as i32;
    let scaled = Rect::new(
        part(icon.left),
        part(icon.top),
        part(icon.width),
        part(icon.height),
    );
    scaled.is_usable().then_some(scaled)
}

pub fn mac_icon_in_points(
    icon: Rect,
    pointer: Point,
    displays: &[(Display, f64)],
) -> Option<Rect> {
    let valid_on = |(display, scale): &(Display, f64)| {
        icon_in_points(icon, *scale).filter(|rect| usable(*rect, display, System::Mac))
    };
    displays
        .iter()
        .find(|(display, _)| display.area.contains(pointer))
        .and_then(valid_on)
        .or_else(|| displays.iter().find_map(valid_on))
}

fn usable(icon: Rect, display: &Display, system: System) -> bool {
    let hangs = system == System::Windows || icon.top <= display.work.top + MENU_BAR_SLACK;
    icon.is_usable() && display.area.contains(middle(icon)) && hangs
}

fn taskbar_edge(display: &Display, anchor: Area) -> Edge {
    let (area, work) = (display.area, display.work);
    let taken = [
        (Edge::Bottom, area.bottom() - work.bottom()),
        (Edge::Top, work.top - area.top),
        (Edge::Left, work.left - area.left),
        (Edge::Right, area.right() - work.right()),
    ];
    let widest = taken
        .into_iter()
        .filter(|(_, gap)| *gap > 0)
        .max_by_key(|(_, gap)| *gap);
    if let Some((edge, _)) = widest {
        return edge;
    }
    let ((x, y), area) = (anchor.center(), Area::from(area));
    let away = [
        (Edge::Bottom, area.bottom() - y),
        (Edge::Top, y - area.top),
        (Edge::Left, x - area.left),
        (Edge::Right, area.right() - x),
    ];
    let nearest = away.into_iter().min_by(|one, two| one.1.total_cmp(&two.1));
    nearest.map_or(Edge::Bottom, |(edge, _)| edge)
}

fn made(at: (f64, f64), size: (f64, f64)) -> Rect {
    let whole = |length: f64| length.round() as i32;
    Rect::new(
        whole(at.0),
        whole(at.1),
        whole(size.0).max(1),
        whole(size.1).max(1),
    )
}

pub fn place_card(
    system: System,
    icon: Option<Rect>,
    pointer: Point,
    display: &Display,
    size: (f64, f64),
) -> Rect {
    let icon = icon.filter(|icon| usable(*icon, display, system));
    let anchor = Area::from(icon.unwrap_or(Rect::new(pointer.0, pointer.1, 0, 0)));
    let (work, scale) = (Area::from(display.work), display.scale);
    let gap = GAP * scale;
    let across = Room::inside((work.left, work.right()), gap);
    let mut down = Room::inside((work.top, work.bottom()), gap);
    if system == System::Mac {
        down.from = work.top + MENU_BAR_GAP * scale;
    }
    let width = (size.0 * scale).min(across.to - across.from);
    let height = (size.1 * scale).min(down.to - down.from);
    let columns = (anchor.left.min(work.right()), anchor.right().max(work.left));
    let rows = (anchor.top.min(work.bottom()), anchor.bottom().max(work.top));
    let (x, y) = anchor.center();
    let at = match (system, taskbar_edge(display, anchor)) {
        (System::Mac, _) => (
            across.kept(anchor.right() - width, width),
            down.kept(rows.1 + MENU_BAR_GAP * scale, height),
        ),
        (_, edge @ (Edge::Bottom | Edge::Top)) => {
            let side = if edge == Edge::Bottom {
                Side::Before
            } else {
                Side::After
            };
            (
                across.kept(x - width / 2.0, width),
                down.beside(rows, height, gap, side),
            )
        }
        (_, edge) => {
            let side = if edge == Edge::Left {
                Side::After
            } else {
                Side::Before
            };
            (
                across.beside(columns, width, gap, side),
                down.kept(y - height / 2.0, height),
            )
        }
    };
    made(at, (width, height))
}

pub fn place_beside(island: Rect, pointer_x: i32, display: &Display, size: (f64, f64)) -> Rect {
    let (island, work, scale) = (Area::from(island), Area::from(display.work), display.scale);
    let gap = GAP * scale;
    let across = Room::inside((work.left, work.right()), gap);
    let down = Room::inside((work.top, work.bottom()), gap);
    let width = (size.0 * scale).min(across.to - across.from);
    let height = (size.1 * scale).min(down.to - down.from);
    let x = f64::from(pointer_x).clamp(island.left, island.right());
    let low = island.center().1 > Area::from(display.area).center().1;
    let side = if low { Side::Before } else { Side::After };
    let rows = (island.top, island.bottom());
    made(
        (
            across.kept(x - width / 2.0, width),
            down.beside(rows, height, gap, side),
        ),
        (width, height),
    )
}
