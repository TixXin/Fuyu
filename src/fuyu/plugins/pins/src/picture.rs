use fuyu_plugin::Env;
use fuyu_system_image::image::{Axis, Color, Fill, Layer, Padding, Step, Turn};

const MAX_PADDING: f64 = 200.0;
const MAX_RADIUS: f64 = 64.0;
const SHADOW_OFFSET: f64 = 8.0;
const SHADOW_BLUR: f64 = 16.0;
const SHADOW_OPACITY: f32 = 0.35;

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub background: String,
    pub padding: f64,
    pub radius: f64,
    pub shadow: bool,
    pub ratio: String,
}

impl Style {
    pub fn read(env: &Env) -> Self {
        Self {
            background: env.setting("beautifyBackground"),
            padding: env.setting("beautifyPadding"),
            radius: env.setting("beautifyRadius"),
            shadow: env.setting("beautifyShadow"),
            ratio: env.setting("beautifyRatio"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Left,
    Right,
    FlipX,
    FlipY,
    Beautify(Style),
}

fn fill(name: &str) -> Option<Fill> {
    let solid = |r, g, b| Some(Fill::Color(Color::rgb(r, g, b)));
    let gradient = |from: [u8; 3], to: [u8; 3]| {
        Some(Fill::Gradient { from: Color::rgb(from[0], from[1], from[2]), to: Color::rgb(to[0], to[1], to[2]) })
    };
    match name {
        "white" => solid(255, 255, 255),
        "light" => solid(242, 242, 247),
        "dark" => solid(28, 28, 30),
        "sunset" => gradient([255, 154, 158], [250, 208, 196]),
        "ocean" => gradient([79, 172, 254], [0, 242, 254]),
        "grape" => gradient([161, 140, 209], [251, 194, 235]),
        "forest" => gradient([67, 233, 123], [56, 249, 215]),
        _ => None,
    }
}

fn ratio(name: &str) -> Option<(u32, u32)> {
    match name {
        "16:9" => Some((16, 9)),
        "4:3" => Some((4, 3)),
        "1:1" => Some((1, 1)),
        _ => None,
    }
}

fn beautify(style: &Style, scale: f32) -> Vec<Step> {
    let s = if scale.is_finite() && scale > 0.0 { f64::from(scale).clamp(0.5, 4.0) } else { 1.0 };
    let pixels = |value: f64, most: f64| (value.clamp(0.0, most) * s).round() as u32;
    let (pad, radius) = (pixels(style.padding, MAX_PADDING), pixels(style.radius, MAX_RADIUS));
    let mut steps = Vec::new();
    if radius > 0 {
        steps.push(Step::Round(radius));
    }
    steps.push(Step::Padding(Padding::new().with_left(pad).with_top(pad).with_right(pad).with_bottom(pad).with_ratio(ratio(&style.ratio))));
    if style.shadow {
        let offset = (SHADOW_OFFSET * s).round() as i32;
        let blur = (SHADOW_BLUR * s).round() as u32;
        steps.push(Step::Shadow(vec![Layer::new().with_blur(blur).with_x(0).with_y(offset).with_opacity(SHADOW_OPACITY)]));
    }
    steps.extend(fill(&style.background).map(Step::Background));
    steps
}

impl Change {
    pub fn steps(&self, scale: f32) -> Vec<Step> {
        match self {
            Self::Left => vec![Step::Rotate(Turn::Left)],
            Self::Right => vec![Step::Rotate(Turn::Right)],
            Self::FlipX => vec![Step::Flip(Axis::Horizontal)],
            Self::FlipY => vec![Step::Flip(Axis::Vertical)],
            Self::Beautify(style) => beautify(style, scale),
        }
    }
}
