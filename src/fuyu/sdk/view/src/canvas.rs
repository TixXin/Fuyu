use serde::{Deserialize, Serialize};

use crate::{Color, Action, Broken, Tone, base::is_default};

/// 一帧最多 512 条指令，所有路径合计最多 4096 个点。
pub const CANVAS_OPS: usize = 512;
const CANVAS_PARTS: usize = 32;
pub const CANVAS_POINTS: usize = 4096;
pub const CANVAS_SIDE: u16 = 4096;

/// 点从左上角起算，往右、往下是正数。区域依次是左、上、宽、高。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum CanvasOp {
    Line { from: (f32, f32), to: (f32, f32), width: f32, tone: Tone },
    Rect { area: (f32, f32, f32, f32), tone: Tone },
    Circle { center: (f32, f32), radius: f32, tone: Tone },
    /// 连成折线。线宽为零时闭合并填色。
    Path { points: Vec<(f32, f32)>, width: f32, tone: Tone },
    Text { at: (f32, f32), text: String, size: f32, tone: Tone },
    Image { area: (f32, f32, f32, f32), asset: String },
    /// 默认从左往右，vertical 为真时从上往下。
    Gradient { area: (f32, f32, f32, f32), from: Tone, to: Tone, #[serde(default)] vertical: bool },
    /// 只画框里的部分。用 Restore 结束，可套 8 层。
    Clip { area: (f32, f32, f32, f32) },
    Restore,
}

/// 把整组指令从一个位置平移到另一个位置，换 key 重新播放。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanvasMove {
    pub key: String,
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub millis: u16,
}

/// 给一段指令换成自己的颜色。老主程序不认识它，照指令里的语气画。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CanvasTint {
    /// 从第几条指令起，从 0 数。
    pub from: u32,
    /// 到第几条为止，不含这一条。
    pub until: u32,
    pub color: Color,
    /// 渐变的另一头。不填就两头一样。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Color>,
}

impl CanvasTint {
    pub const fn new(from: u32, until: u32, color: Color) -> Self {
        Self { from, until, color, to: None }
    }
}

/// 让一段指令自己平移，别的不动。老主程序不认识它，直接画在原位。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CanvasPart {
    /// 从第几条指令起，从 0 数。
    pub from: u32,
    /// 到第几条为止，不含这一条。
    pub until: u32,
    pub motion: CanvasMove,
}

impl CanvasPart {
    pub const fn new(from: u32, until: u32, motion: CanvasMove) -> Self {
        Self { from, until, motion }
    }
}

/// 一帧画面。窗口变窄时等比缩小，事件仍用原坐标。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub ops: Vec<CanvasOp>,
    /// 哪几条指令用自己的颜色。几段重叠时听后面的。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tints: Vec<CanvasTint>,
    /// 哪几条指令自己动，最多 32 段，`key` 各不相同。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<CanvasPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<CanvasMove>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
}

/// 点击和拖动带回的值。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanvasPoint {
    pub phase: CanvasPhase,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CanvasPhase {
    Click,
    Start,
    Drag,
    End,
    /// 拖动被 Esc 或窗口失焦打断：没有 `end` 了，丢掉这一笔。
    Cancel,
}

pub fn canvas(name: impl Into<String>, width: u16, height: u16, ops: impl IntoIterator<Item = CanvasOp>) -> Canvas {
    Canvas { name: name.into(), width, height, ops: ops.into_iter().collect(), tints: Vec::new(), parts: Vec::new(), motion: None, on: Action::default() }
}

fn point((x, y): (f32, f32)) -> bool {
    x.abs() <= f32::from(CANVAS_SIDE) && y.abs() <= f32::from(CANVAS_SIDE)
}

fn positive(n: f32) -> bool {
    n > 0.0 && n <= f32::from(CANVAS_SIDE)
}

fn rect((x, y, w, h): (f32, f32, f32, f32)) -> bool {
    point((x, y)) && positive(w) && positive(h)
}

impl Canvas {
    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }

    /// 接着画这几条，都用这个颜色。画布里的颜色照原样画，不会替你调深浅。
    pub fn colored(self, color: Color, ops: impl IntoIterator<Item = CanvasOp>) -> Self {
        self.tinted(color, None, ops)
    }

    /// 接着画这几条，渐变从 `color` 到 `to`。不是渐变的用 `color`。
    pub fn washed(self, color: Color, to: Color, ops: impl IntoIterator<Item = CanvasOp>) -> Self {
        self.tinted(color, Some(to), ops)
    }

    /// 接着画这几条，它们自己按 `motion` 平移。
    pub fn moving(mut self, motion: CanvasMove, ops: impl IntoIterator<Item = CanvasOp>) -> Self {
        let from = self.ops.len() as u32;
        self.ops.extend(ops);
        self.parts.push(CanvasPart { from, until: self.ops.len() as u32, motion });
        self
    }

    fn tinted(mut self, color: Color, to: Option<Color>, ops: impl IntoIterator<Item = CanvasOp>) -> Self {
        let from = self.ops.len() as u32;
        self.ops.extend(ops);
        self.tints.push(CanvasTint { from, until: self.ops.len() as u32, color, to });
        self
    }

    pub fn motion(mut self, motion: CanvasMove) -> Self {
        self.motion = Some(motion);
        self
    }

    pub fn check(&self) -> Result<(), Broken> {
        if self.name.trim().is_empty() {
            return Err(Broken::Unnamed("画布"));
        }
        let side = 1..=CANVAS_SIDE;
        if !side.contains(&self.width) || !side.contains(&self.height) || self.ops.len() > CANVAS_OPS || self.tints.len() > CANVAS_OPS
            || self.motion.as_ref().is_some_and(|m| !point(m.from) || !point(m.to) || m.millis == 0)
        {
            return Err(Broken::InvalidCanvas);
        }
        if self.tints.iter().any(|tint| tint.from > tint.until || tint.until as usize > self.ops.len()) {
            return Err(Broken::InvalidCanvas);
        }
        let mut keys = std::collections::BTreeSet::new();
        if self.parts.len() > CANVAS_PARTS || self.parts.iter().any(|part| {
            let motion = &part.motion;
            part.from > part.until || part.until as usize > self.ops.len() || motion.millis == 0
                || !point(motion.from) || !point(motion.to) || !keys.insert(motion.key.as_str())
        }) {
            return Err(Broken::InvalidCanvas);
        }
        let (mut clips, mut count, mut images) = (0, 0, 0);
        for op in &self.ops {
            let ok = match op {
                CanvasOp::Line { from, to, width, .. } => point(*from) && point(*to) && *width > 0.0 && *width <= 128.0,
                CanvasOp::Rect { area, .. } | CanvasOp::Gradient { area, .. } => rect(*area),
                CanvasOp::Circle { center, radius, .. } => point(*center) && positive(*radius),
                CanvasOp::Path { points, width, .. } => {
                    count += points.len();
                    let least = if *width == 0.0 { 3 } else { 2 };
                    count <= CANVAS_POINTS && points.len() >= least
                        && (0.0..=128.0).contains(width) && points.iter().copied().all(point)
                }
                CanvasOp::Text { at, text, size, .. } => point(*at) && (1.0..=256.0).contains(size) && text.len() <= 1024 && !text.contains(['\n', '\r']),
                CanvasOp::Image { area, asset } => {
                    images += 1;
                    images <= 16 && rect(*area) && !asset.trim().is_empty() && !asset.contains("://") && !asset.starts_with("qr:")
                }
                CanvasOp::Clip { area } => {
                    clips += 1;
                    clips <= 8 && rect(*area)
                }
                CanvasOp::Restore => {
                    clips -= 1;
                    clips >= 0
                }
            };
            if !ok {
                return Err(Broken::InvalidCanvas);
            }
        }
        if clips == 0 { Ok(()) } else { Err(Broken::InvalidCanvas) }
    }
}
