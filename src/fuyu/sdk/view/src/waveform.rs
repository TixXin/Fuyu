use serde::{Deserialize, Serialize};

use crate::base::{Tone, is_default};

/// 波形画什么。音量都是 0 到 1。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Sound {
    /// 一串现成的电平，画成不动的。
    Levels(Vec<f32>),
    /// 绑一路活数据，跟着声音动。
    Live(String),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum WaveStyle {
    /// 几根跳动的条，0 是铺满。
    Bars(u8),
    /// 波浪线。
    Wave,
    /// 往左走的录音条。
    Trace,
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "crate::unknown")] ()),
}

/// 波形。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Waveform {
    /// 读屏名字，空着就不给读屏念。
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    pub sound: Sound,
    /// 不填：现成电平画成一排条，活数据画 5 根跳动的条。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<WaveStyle>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 多高，0 是按样式的默认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub height: u32,
}

impl Waveform {
    pub fn new(sound: Sound) -> Self {
        Self { sound, name: Default::default(), style: None, tone: Default::default(), height: Default::default() }
    }
}

crate::setters!(Waveform { with_name => name: String });

pub fn waveform(name: impl Into<String>, sound: Sound) -> Waveform {
    Waveform { name: name.into(), sound, style: None, tone: Tone::default(), height: 0 }
}

impl Waveform {
    pub fn style(mut self, style: WaveStyle) -> Self {
        self.style = Some(style);
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn height(mut self, height: u32) -> Self {
        self.height = height;
        self
    }
}
