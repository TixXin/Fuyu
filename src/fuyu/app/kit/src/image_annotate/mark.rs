pub const INKS: [u32; 8] = [0xFF3B30, 0xFF9500, 0xFFCC00, 0x34C759, 0x0A84FF, 0xAF52DE, 0xFFFFFF, 0x000000];
pub const LINE_HEIGHT: f32 = 1.3;

const LINE: [f32; 3] = [2.0, 4.0, 8.0];
const TEXT: [f32; 3] = [16.0, 22.0, 32.0];
const BADGE: [f32; 3] = [11.0, 14.0, 18.0];
const HIGHLIGHTER: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
}

impl Dot {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    fn shifted(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Span {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Span {
    pub fn between(a: Dot, b: Dot) -> Self {
        Self { x: a.x.min(b.x), y: a.y.min(b.y), width: (b.x - a.x).abs(), height: (b.y - a.y).abs() }
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn grown(self, by: f32) -> Self {
        Self { x: self.x - by, y: self.y - by, width: self.width + by * 2.0, height: self.height + by * 2.0 }
    }

    pub fn holds(self, dot: Dot, slack: f32) -> bool {
        dot.x >= self.x - slack && dot.x <= self.right() + slack && dot.y >= self.y - slack && dot.y <= self.bottom() + slack
    }

    fn around(points: &[Dot]) -> Self {
        let Some(first) = points.first() else { return Self::default() };
        let (low, high) = points.iter().fold((*first, *first), |(low, high), dot| (Dot::new(low.x.min(dot.x), low.y.min(dot.y)), Dot::new(high.x.max(dot.x), high.y.max(dot.y))));
        Self::between(low, high)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Rect,
    Ellipse,
    Line,
    Arrow,
    Pen,
    Highlighter,
    Text,
    Mosaic,
    Blur,
    Spotlight,
    Magnify,
    Number,
}

impl Tool {
    pub const ALL: [Self; 12] = [Self::Rect, Self::Ellipse, Self::Line, Self::Arrow, Self::Pen, Self::Highlighter, Self::Text, Self::Mosaic, Self::Blur, Self::Spotlight, Self::Magnify, Self::Number];

    pub const fn letter(self) -> &'static str {
        match self {
            Self::Rect => "r",
            Self::Ellipse => "e",
            Self::Line => "l",
            Self::Arrow => "a",
            Self::Pen => "p",
            Self::Highlighter => "h",
            Self::Text => "i",
            Self::Mosaic => "x",
            Self::Blur => "b",
            Self::Spotlight => "s",
            Self::Magnify => "z",
            Self::Number => "n",
        }
    }

    pub fn from_letter(letter: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.letter().eq_ignore_ascii_case(letter))
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Rect => "square",
            Self::Ellipse => "circle",
            Self::Line => "minus",
            Self::Arrow => "move-up-right",
            Self::Pen => "pencil",
            Self::Highlighter => "highlighter",
            Self::Text => "type",
            Self::Mosaic => "grid-3x3",
            Self::Blur => "droplets",
            Self::Spotlight => "focus",
            Self::Magnify => "zoom-in",
            Self::Number => "hash",
        }
    }

    pub const fn colored(self) -> bool {
        !matches!(self, Self::Mosaic | Self::Blur | Self::Spotlight)
    }

    pub const fn leveled(self) -> bool {
        !matches!(self, Self::Spotlight)
    }

    pub const fn fills(self) -> bool {
        matches!(self, Self::Rect | Self::Ellipse)
    }

    pub const fn boxes(self) -> bool {
        matches!(self, Self::Text)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Soft,
    Solid,
}

impl Fill {
    pub const fn next(self) -> Self {
        match self {
            Self::None => Self::Soft,
            Self::Soft => Self::Solid,
            Self::Solid => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Thin,
    #[default]
    Medium,
    Thick,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Thin, Self::Medium, Self::Thick];

    fn pick(self, sizes: [f32; 3]) -> f32 {
        sizes[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub color: u32,
    pub level: Level,
    pub fill: Fill,
    pub boxed: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self { color: INKS[0], level: Level::Medium, fill: Fill::None, boxed: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Rect { from: Dot, to: Dot, fill: Fill },
    Ellipse { from: Dot, to: Dot, fill: Fill },
    Line { from: Dot, to: Dot },
    Arrow { from: Dot, to: Dot },
    Pen { points: Vec<Dot> },
    Highlighter { points: Vec<Dot> },
    Text { at: Dot, text: String, boxed: bool },
    Mosaic { from: Dot, to: Dot, auto: bool },
    Blur { from: Dot, to: Dot },
    Spotlight { from: Dot, to: Dot },
    Magnify { from: Dot, to: Dot },
    Number { at: Dot, value: u32 },
    Patch { from: Dot, to: Dot, lines: Vec<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Start,
    End,
    NorthWest,
    NorthEast,
    SouthWest,
    SouthEast,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub color: Option<u32>,
    pub level: Option<Level>,
    pub fill: Option<Fill>,
    pub boxed: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub color: u32,
    pub size: f32,
    pub kind: Kind,
}

impl Mark {
    pub fn is_patch(&self) -> bool {
        matches!(self.kind, Kind::Patch { .. })
    }
}

pub fn next_number(marks: &[Mark]) -> u32 {
    marks.iter().filter_map(|mark| if let Kind::Number { value, .. } = mark.kind { Some(value) } else { None }).max().unwrap_or(0).saturating_add(1)
}

pub fn snapped(from: Dot, to: Dot) -> Dot {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    let length = dx * angle.cos() + dy * angle.sin();
    let round = |value: f32| (value * 100.0).round() / 100.0;
    Dot::new(round(from.x + angle.cos() * length), round(from.y + angle.sin() * length))
}

fn segment_distance(dot: Dot, a: Dot, b: Dot) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let along = if length == 0.0 { 0.0 } else { (((dot.x - a.x) * dx + (dot.y - a.y) * dy) / length).clamp(0.0, 1.0) };
    dot.distance(Dot::new(a.x + along * dx, a.y + along * dy))
}

fn near_line(points: &[Dot], dot: Dot, reach: f32) -> bool {
    match points {
        [one] => dot.distance(*one) <= reach,
        _ => points.windows(2).any(|pair| segment_distance(dot, pair[0], pair[1]) <= reach),
    }
}

impl Mark {
    pub fn start(tool: Tool, at: Dot, style: Style, scale: f32, marks: &[Mark]) -> Option<Self> {
        let width = style.level.pick(LINE) * scale;
        let (from, to, color) = (at, at, style.color);
        let (size, kind) = match tool {
            Tool::Rect => (width, Kind::Rect { from, to, fill: style.fill }),
            Tool::Ellipse => (width, Kind::Ellipse { from, to, fill: style.fill }),
            Tool::Line => (width, Kind::Line { from, to }),
            Tool::Arrow => (width, Kind::Arrow { from, to }),
            Tool::Mosaic => (width, Kind::Mosaic { from, to, auto: false }),
            Tool::Blur => (width, Kind::Blur { from, to }),
            Tool::Spotlight => (width, Kind::Spotlight { from, to }),
            Tool::Magnify => (width, Kind::Magnify { from, to }),
            Tool::Pen => (width, Kind::Pen { points: vec![at] }),
            Tool::Highlighter => (width * HIGHLIGHTER, Kind::Highlighter { points: vec![at] }),
            Tool::Number => (style.level.pick(BADGE) * scale, Kind::Number { at, value: next_number(marks) }),
            Tool::Text => return None,
        };
        Some(Self { color, size, kind })
    }

    pub fn text(at: Dot, text: impl Into<String>, style: Style, scale: f32) -> Self {
        Self { color: style.color, size: style.level.pick(TEXT) * scale, kind: Kind::Text { at, text: text.into(), boxed: style.boxed } }
    }

    pub fn redaction(area: Span) -> Self {
        let (from, to) = (Dot::new(area.x, area.y), Dot::new(area.right(), area.bottom()));
        Self { color: INKS[7], size: (area.height / 6.0).max(2.0), kind: Kind::Mosaic { from, to, auto: true } }
    }

    pub fn tool(&self) -> Tool {
        match self.kind {
            Kind::Rect { .. } => Tool::Rect,
            Kind::Ellipse { .. } => Tool::Ellipse,
            Kind::Line { .. } => Tool::Line,
            Kind::Arrow { .. } => Tool::Arrow,
            Kind::Pen { .. } => Tool::Pen,
            Kind::Highlighter { .. } => Tool::Highlighter,
            Kind::Text { .. } => Tool::Text,
            Kind::Mosaic { .. } => Tool::Mosaic,
            Kind::Blur { .. } => Tool::Blur,
            Kind::Spotlight { .. } => Tool::Spotlight,
            Kind::Magnify { .. } => Tool::Magnify,
            Kind::Number { .. } => Tool::Number,
            Kind::Patch { .. } => Tool::Text,
        }
    }

    pub fn extend(&mut self, dot: Dot, snap: bool) {
        match &mut self.kind {
            Kind::Pen { points } | Kind::Highlighter { points } => {
                if points.last().is_none_or(|last| last.distance(dot) >= 1.0) {
                    points.push(dot);
                }
            }
            Kind::Line { from, to } => *to = if snap { snapped(*from, dot) } else { dot },
            Kind::Rect { to, .. } | Kind::Ellipse { to, .. } | Kind::Arrow { to, .. } | Kind::Mosaic { to, .. } | Kind::Blur { to, .. } | Kind::Spotlight { to, .. } | Kind::Magnify { to, .. } => *to = dot,
            Kind::Text { .. } | Kind::Number { .. } | Kind::Patch { .. } => {}
        }
    }

    pub fn meaningful(&self) -> bool {
        match &self.kind {
            Kind::Rect { from, to, .. } | Kind::Ellipse { from, to, .. } | Kind::Mosaic { from, to, .. } | Kind::Blur { from, to } | Kind::Spotlight { from, to } | Kind::Magnify { from, to } => {
                let span = Span::between(*from, *to);
                span.width >= 3.0 && span.height >= 3.0
            }
            Kind::Line { from, to } | Kind::Arrow { from, to } => from.distance(*to) >= 4.0,
            Kind::Pen { points } | Kind::Highlighter { points } => points.len() >= 2,
            Kind::Text { text, .. } => !text.trim().is_empty(),
            Kind::Number { .. } | Kind::Patch { .. } => true,
        }
    }

    pub fn bounds(&self) -> Span {
        match &self.kind {
            Kind::Rect { from, to, .. } | Kind::Ellipse { from, to, .. } | Kind::Magnify { from, to } | Kind::Line { from, to } => Span::between(*from, *to).grown(self.size),
            Kind::Mosaic { from, to, .. } | Kind::Blur { from, to } | Kind::Spotlight { from, to } | Kind::Patch { from, to, .. } => Span::between(*from, *to).grown(1.0),
            Kind::Arrow { from, to } => Span::between(*from, *to).grown((self.size * 4.0).max(10.0) + self.size),
            Kind::Pen { points } | Kind::Highlighter { points } => Span::around(points).grown(self.size),
            Kind::Text { at, text, .. } => {
                let longest = text.lines().map(|line| line.chars().count()).max().unwrap_or(0) as f32;
                let lines = text.split('\n').count() as f32;
                Span { x: at.x, y: at.y, width: longest * self.size * 1.1, height: lines * self.size * LINE_HEIGHT }.grown(self.size * 0.5)
            }
            Kind::Number { at, .. } => Span { x: at.x, y: at.y, width: 0.0, height: 0.0 }.grown(self.size + 2.0),
        }
    }

    pub fn hit(&self, dot: Dot, slack: f32) -> bool {
        match &self.kind {
            Kind::Rect { from, to, fill } => ring(Span::between(*from, *to), dot, slack + self.size / 2.0, *fill != Fill::None),
            Kind::Spotlight { from, to } => ring(Span::between(*from, *to), dot, slack + 2.0, false),
            Kind::Ellipse { from, to, fill } => {
                let span = Span::between(*from, *to);
                let (rx, ry) = (span.width / 2.0, span.height / 2.0);
                let reach = slack + self.size / 2.0;
                if rx < reach || ry < reach {
                    return span.holds(dot, reach);
                }
                let distance = ((dot.x - span.x - rx) / rx).hypot((dot.y - span.y - ry) / ry);
                (distance - 1.0).abs() * rx.min(ry) <= reach || (*fill != Fill::None && distance < 1.0)
            }
            Kind::Mosaic { from, to, .. } | Kind::Blur { from, to } | Kind::Magnify { from, to } => Span::between(*from, *to).holds(dot, slack),
            Kind::Line { from, to } => near_line(&[*from, *to], dot, slack + self.size / 2.0),
            Kind::Arrow { from, to } => near_line(&[*from, *to], dot, slack + self.size),
            Kind::Pen { points } | Kind::Highlighter { points } => near_line(points, dot, slack + self.size / 2.0),
            Kind::Text { .. } | Kind::Number { .. } => self.bounds().holds(dot, slack),
            Kind::Patch { .. } => false,
        }
    }

    pub fn handles(&self) -> Vec<(Handle, Dot)> {
        match &self.kind {
            Kind::Line { from, to } | Kind::Arrow { from, to } => vec![(Handle::Start, *from), (Handle::End, *to)],
            Kind::Rect { from, to, .. } | Kind::Ellipse { from, to, .. } | Kind::Mosaic { from, to, .. } | Kind::Blur { from, to } | Kind::Spotlight { from, to } | Kind::Magnify { from, to } => {
                let span = Span::between(*from, *to);
                vec![
                    (Handle::NorthWest, Dot::new(span.x, span.y)),
                    (Handle::NorthEast, Dot::new(span.right(), span.y)),
                    (Handle::SouthEast, Dot::new(span.right(), span.bottom())),
                    (Handle::SouthWest, Dot::new(span.x, span.bottom())),
                ]
            }
            Kind::Pen { .. } | Kind::Highlighter { .. } | Kind::Text { .. } | Kind::Number { .. } | Kind::Patch { .. } => Vec::new(),
        }
    }

    pub fn moved(&self, dx: f32, dy: f32) -> Self {
        let mut mark = self.clone();
        match &mut mark.kind {
            Kind::Pen { points } | Kind::Highlighter { points } => points.iter_mut().for_each(|dot| *dot = dot.shifted(dx, dy)),
            Kind::Text { at, .. } | Kind::Number { at, .. } => *at = at.shifted(dx, dy),
            Kind::Rect { from, to, .. } | Kind::Ellipse { from, to, .. } | Kind::Line { from, to } | Kind::Arrow { from, to } | Kind::Mosaic { from, to, .. } | Kind::Blur { from, to } | Kind::Spotlight { from, to } | Kind::Magnify { from, to } | Kind::Patch { from, to, .. } => {
                *from = from.shifted(dx, dy);
                *to = to.shifted(dx, dy);
            }
        }
        mark
    }

    pub fn dragged(&self, handle: Handle, dot: Dot) -> Self {
        let mut mark = self.clone();
        match &mut mark.kind {
            Kind::Line { from, to } | Kind::Arrow { from, to } => match handle {
                Handle::Start => *from = dot,
                Handle::End => *to = dot,
                _ => {}
            },
            Kind::Rect { from, to, .. } | Kind::Ellipse { from, to, .. } | Kind::Mosaic { from, to, .. } | Kind::Blur { from, to } | Kind::Spotlight { from, to } | Kind::Magnify { from, to } => {
                let span = Span::between(*from, *to);
                let opposite = match handle {
                    Handle::NorthWest => Dot::new(span.right(), span.bottom()),
                    Handle::NorthEast => Dot::new(span.x, span.bottom()),
                    Handle::SouthEast => Dot::new(span.x, span.y),
                    Handle::SouthWest => Dot::new(span.right(), span.y),
                    Handle::Start | Handle::End => return self.clone(),
                };
                (*from, *to) = (opposite, dot);
            }
            _ => {}
        }
        mark
    }

    pub fn restyled(&self, change: Change, scale: f32) -> Self {
        let mut mark = self.clone();
        let tool = mark.tool();
        match &mut mark.kind {
            Kind::Rect { fill, .. } | Kind::Ellipse { fill, .. } => *fill = change.fill.unwrap_or(*fill),
            Kind::Text { boxed, .. } => *boxed = change.boxed.unwrap_or(*boxed),
            _ => {}
        }
        if let Some(color) = change.color
            && tool.colored()
        {
            mark.color = color;
        }
        if let Some(level) = change.level
            && tool.leveled()
        {
            mark.size = match tool {
                Tool::Text => level.pick(TEXT),
                Tool::Number => level.pick(BADGE),
                Tool::Highlighter => level.pick(LINE) * HIGHLIGHTER,
                _ => level.pick(LINE),
            } * scale;
        }
        mark
    }

    pub fn level(&self, scale: f32) -> Option<Level> {
        Level::ALL.into_iter().find(|level| (self.restyled(Change { level: Some(*level), ..Change::default() }, scale).size - self.size).abs() < 0.01)
    }
}

fn ring(span: Span, dot: Dot, reach: f32, solid: bool) -> bool {
    let hollow = span.width > reach * 2.0 && span.height > reach * 2.0 && span.grown(-reach).holds(dot, 0.0);
    span.holds(dot, reach) && (solid || !hollow)
}

pub fn mark_at(marks: &[Mark], dot: Dot, slack: f32) -> Option<usize> {
    marks.iter().rposition(|mark| mark.hit(dot, slack))
}

pub fn redaction_at(marks: &[Mark], dot: Dot) -> Option<usize> {
    marks.iter().rposition(|mark| matches!(mark.kind, Kind::Mosaic { auto: true, from, to } if Span::between(from, to).holds(dot, 0.0)))
}
