use serde::{Deserialize, Serialize};

use crate::{Broken, base::is_default};

/// 雪碧图的一格。列、行都从零起算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteFrame {
    pub column: u16,
    pub row: u16,
    pub millis: u16,
}

/// 动作名改变就从头播放。每个动作最多 256 帧。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sprite {
    pub name: String,
    pub atlas: String,
    pub cell: (u16, u16),
    pub action: String,
    pub frames: Vec<SpriteFrame>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub height: u16,
}

pub fn sprite(name: impl Into<String>, atlas: impl Into<String>, cell: (u16, u16), action: impl Into<String>, frames: impl IntoIterator<Item = SpriteFrame>) -> Sprite {
    Sprite { name: name.into(), atlas: atlas.into(), cell, action: action.into(), frames: frames.into_iter().collect(), height: 0 }
}

impl Sprite {
    /// 画多高。默认按一格的原高画。
    pub fn height(mut self, height: u16) -> Self {
        self.height = height;
        self
    }

    pub fn check(&self) -> Result<(), Broken> {
        if self.name.trim().is_empty() {
            return Err(Broken::Unnamed("雪碧图"));
        }
        let (w, h) = self.cell;
        let valid = |index: u16, side: u16| (u32::from(index) + 1) * u32::from(side) <= 8192;
        if self.atlas.trim().is_empty() || self.atlas.contains("://") || self.atlas.starts_with("qr:") || self.action.trim().is_empty()
            || !(1..=2048).contains(&w) || !(1..=2048).contains(&h) || self.height > 2048
            || u32::from(self.height) * u32::from(w) > 4096 * u32::from(h)
            || !(1..=256).contains(&self.frames.len())
            || self.frames.iter().any(|f| f.millis < 20 || !valid(f.column, w) || !valid(f.row, h))
        {
            return Err(Broken::InvalidSprite);
        }
        Ok(())
    }
}
