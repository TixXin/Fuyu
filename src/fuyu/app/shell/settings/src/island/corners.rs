use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
    input::Limits,
};
use app_shell_core::settings::{CornerSplit, Corners, IslandSettings, MAX_BAR_CORNER_RADIUS, MAX_CORNER_RADIUS};
use gpui::SharedString;

use crate::{
    Facts,
    row::{Own, PIXELS, Say, key, say},
};

#[derive(Clone, Copy)]
enum Face {
    Panel,
    Bar,
    Peek,
}

const SPLITS: [(CornerSplit, &str, Say); 4] = [
    (CornerSplit::Follow, "follow", ("跟收起的岛", "Same as closed")),
    (CornerSplit::All, "all", ("四角一起", "All four")),
    (CornerSplit::Pair, "pair", ("上下分开", "Top and bottom")),
    (CornerSplit::Each, "each", ("四角独立", "Each corner")),
];

impl Face {
    fn path(self) -> &'static str {
        match self {
            Self::Panel => "panel_corners",
            Self::Bar => "bar_corners",
            Self::Peek => "peek_corners",
        }
    }

    fn title(self) -> Say {
        match self {
            Self::Panel => ("面板圆角怎么调", "Panel corner control"),
            Self::Bar => ("收起的岛圆角怎么调", "Closed island corner control"),
            Self::Peek => ("浮笺圆角", "Glance corners"),
        }
    }

    fn most(self) -> f64 {
        match self {
            Self::Bar => MAX_BAR_CORNER_RADIUS,
            Self::Panel | Self::Peek => MAX_CORNER_RADIUS,
        }
    }

    fn corners(self, now: &IslandSettings) -> Corners {
        match self {
            Self::Panel => now.panel_corners,
            Self::Bar => now.bar_corners,
            Self::Peek => now.peek_corners,
        }
    }

    fn radii(self, now: &IslandSettings) -> [f64; 4] {
        match self {
            Self::Panel => now.panel_radii(),
            Self::Bar => now.bar_radii(),
            Self::Peek => now.peek_radii(),
        }
    }

    fn wear(self, now: &mut IslandSettings, corners: Corners) {
        match self {
            Self::Panel => now.panel_corners = corners,
            Self::Bar => now.bar_corners = corners,
            Self::Peek => now.peek_corners = corners,
        }
    }
}

fn sliders(face: Face, split: CornerSplit) -> &'static [(&'static str, Say)] {
    match split {
        CornerSplit::Follow => &[],
        CornerSplit::All if matches!(face, Face::Peek) => &[("top_left", ("浮笺圆角大小", "Glance corner radius"))],
        CornerSplit::All => &[],
        CornerSplit::Pair => &[("top_left", ("上面两角", "Top corners")), ("bottom_left", ("下面两角", "Bottom corners"))],
        CornerSplit::Each => &[
            ("top_left", ("左上角", "Top left")),
            ("top_right", ("右上角", "Top right")),
            ("bottom_left", ("左下角", "Bottom left")),
            ("bottom_right", ("右下角", "Bottom right")),
        ],
    }
}

fn chosen(split: CornerSplit) -> SharedString {
    SPLITS.iter().find(|(known, _, _)| *known == split).map_or("all", |(_, id, _)| id).into()
}

fn fields(face: Face, now: &IslandSettings, lang: Lang) -> Vec<Field> {
    let split = face.corners(now).split;
    let options = SPLITS
        .iter()
        .filter(|(split, _, _)| matches!(face, Face::Peek) || *split != CornerSplit::Follow)
        .map(|(_, id, name)| Opt::new(*id, say(*name, lang)))
        .collect();
    let usual = IslandSettings::default();
    let control = Control::Choice { options, value: chosen(split), cards: false };
    let choice = Field::new(key(&format!("{}.split", face.path())), say(face.title(), lang), control)
        .help(say(("贴在屏幕顶上时，上面两个角固定贴边", "While docked to the top, the top two corners stay flush"), lang))
        .default(Value::Text(chosen(face.corners(&usual).split)));
    let radii = face.radii(now);
    let all = face.radii(&usual)[0];
    let rows = sliders(face, split).iter().map(|(corner, title)| {
        let at = match *corner {
            "top_left" => 0,
            "top_right" => 1,
            "bottom_right" => 2,
            _ => 3,
        };
        let control = Control::Slider {
            value: radii[at],
            limits: Limits { min: 0.0, max: face.most(), step: 1.0 },
            unit: say(PIXELS, lang),
            bound: None,
        };
        Field::new(key(&format!("{}.{corner}", face.path())), say(*title, lang), control).default(Value::Number(all))
    });
    std::iter::once(choice).chain(rows).collect()
}

fn store(face: Face, now: &mut IslandSettings, path: &str, value: &Value) -> bool {
    let Some(leaf) = path.strip_prefix(face.path()).and_then(|rest| rest.strip_prefix('.')) else {
        return false;
    };
    let mut corners = face.corners(now);
    let radii = face.radii(now);
    match (leaf, value) {
        ("split", Value::Text(id)) => {
            let Some((split, _, _)) = SPLITS.iter().find(|(_, known, _)| *known == id.as_ref()) else {
                return false;
            };
            if *split == CornerSplit::Follow && !matches!(face, Face::Peek) {
                return false;
            }
            corners.split = *split;
            let [top_left, _, _, bottom_left] = radii;
            corners.set(if *split == CornerSplit::Pair { [top_left, top_left, bottom_left, bottom_left] } else { radii });
            if *split == CornerSplit::All {
                match face {
                    Face::Panel => now.corner_radius = top_left,
                    Face::Bar => now.bar_corner_radius = top_left,
                    Face::Peek => {}
                }
            }
        }
        (leaf, Value::Number(radius)) if radius.is_finite() => {
            let radius = radius.clamp(0.0, face.most());
            corners.set(radii);
            let pair = corners.split == CornerSplit::Pair;
            match leaf {
                "top_left" => {
                    corners.top_left = radius;
                    if pair {
                        corners.top_right = radius;
                    }
                }
                "top_right" => corners.top_right = radius,
                "bottom_right" => corners.bottom_right = radius,
                "bottom_left" => {
                    corners.bottom_left = radius;
                    if pair {
                        corners.bottom_right = radius;
                    }
                }
                _ => return false,
            }
        }
        _ => return false,
    }
    face.wear(now, corners);
    true
}

pub const PANEL: Own = Own {
    fields: |now, _: &Facts, lang| fields(Face::Panel, now, lang),
    store: |now, _: &Facts, path, value| store(Face::Panel, now, path, value),
};

pub const BAR: Own = Own {
    fields: |now, _: &Facts, lang| fields(Face::Bar, now, lang),
    store: |now, _: &Facts, path, value| store(Face::Bar, now, path, value),
};

pub const PEEK: Own = Own {
    fields: |now, _: &Facts, lang| fields(Face::Peek, now, lang),
    store: |now, _: &Facts, path, value| store(Face::Peek, now, path, value),
};
