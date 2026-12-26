use serde::{Deserialize, Serialize};

pub const USUAL: (f32, f32) = (1_120.0, 760.0);
pub const LEAST: (f32, f32) = (480.0, 400.0);
const GRIP: (f32, f32) = (120.0, 24.0);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

fn side(wanted: f32, least: f32, room: f32) -> f32 {
    wanted.max(least).min(room.max(least))
}

fn middle(width: f32, height: f32, screen: Area) -> Place {
    let width = side(width, LEAST.0, screen.width);
    let height = side(height, LEAST.1, screen.height);
    Place {
        x: screen.x + ((screen.width - width) / 2.0).max(0.0),
        y: screen.y + ((screen.height - height) / 2.0).max(0.0),
        width,
        height,
        maximized: false,
    }
}

fn grip_on(place: &Place, screen: &Area) -> bool {
    let across = (place.x + place.width).min(screen.x + screen.width) - place.x.max(screen.x);
    let below = screen.y + screen.height - place.y;
    across >= GRIP.0 && place.y >= screen.y && below >= GRIP.1
}

pub fn fit(kept: Option<Place>, screens: &[Area]) -> Place {
    let first = screens.first().copied().unwrap_or(Area {
        x: 0.0,
        y: 0.0,
        width: USUAL.0,
        height: USUAL.1,
    });
    let Some(kept) = kept.filter(|kept| {
        [kept.x, kept.y, kept.width, kept.height]
            .iter()
            .all(|side| side.is_finite())
    }) else {
        return middle(USUAL.0, USUAL.1, first);
    };
    let kept = Place {
        width: kept.width.max(LEAST.0),
        height: kept.height.max(LEAST.1),
        ..kept
    };
    if screens.iter().any(|screen| grip_on(&kept, screen)) {
        return kept;
    }
    Place {
        maximized: kept.maximized,
        ..middle(kept.width, kept.height, first)
    }
}
