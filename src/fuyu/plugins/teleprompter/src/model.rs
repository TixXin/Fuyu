use fuyu_plugin::Env;
use fuyu_plugin::view::{Size, TimedLine, timed_line};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const MAX_SCRIPTS: usize = 50;
pub const MAX_TITLE_CHARS: usize = 80;
pub const MAX_BODY_CHARS: usize = 20_000;

pub const SPEED_MIN: u32 = 12;
pub const SPEED_MAX: u32 = 120;
pub const SPEED_STEP: i32 = 6;
pub const SPEED_PRESETS: [u32; 4] = [20, 32, 48, 68];

pub const FONT_MIN: u32 = 13;
pub const FONT_MAX: u32 = 24;
pub const FONT_STEP: i32 = 1;
pub const FONT_PRESETS: [u32; 5] = [14, 16, 18, 20, 22];

pub const VISIBLE_LINES_OPTIONS: [u8; 4] = [3, 4, 5, 6];
pub const COUNTDOWN_OPTIONS: [u8; 3] = [0, 3, 5];

const TYPICAL_STAGE_WIDTH: f64 = 480.0;
const TYPICAL_STAGE_HEIGHT: f64 = 230.0;
const MAX_TIMED_BYTES: usize = 160 * 1024;
const TIMED_LINE_OVERHEAD: usize = 48;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineHeightMode {
    Compact,
    #[default]
    Normal,
    Relaxed,
}

impl LineHeightMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "compact" => Some(Self::Compact),
            "normal" => Some(Self::Normal),
            "relaxed" => Some(Self::Relaxed),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Normal => "normal",
            Self::Relaxed => "relaxed",
        }
    }

    pub const fn ratio(self) -> f64 {
        match self {
            Self::Compact => 1.45,
            Self::Normal => 1.65,
            Self::Relaxed => 1.9,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlignMode {
    Left,
    #[default]
    Center,
}

impl TextAlignMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarStyle {
    #[default]
    Percent,
    Icon,
    Title,
}

impl BarStyle {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "percent" => Some(Self::Percent),
            "icon" => Some(Self::Icon),
            "title" => Some(Self::Title),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Percent => "percent",
            Self::Icon => "icon",
            Self::Title => "title",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrompterScript {
    pub id: String,
    pub title: String,
    pub body: String,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrompterSettings {
    pub speed: u32,
    pub font_size: u32,
    pub line_height: LineHeightMode,
    pub visible_lines: u8,
    pub align: TextAlignMode,
    pub pause_on_hover: bool,
    pub countdown_sec: u8,
    pub loop_playback: bool,
    pub show_guide: bool,
    pub show_progress: bool,
    pub show_in_bar: bool,
    pub bar_style: BarStyle,
}

impl Default for PrompterSettings {
    fn default() -> Self {
        Self {
            speed: 32,
            font_size: 16,
            line_height: LineHeightMode::Normal,
            visible_lines: 4,
            align: TextAlignMode::Center,
            pause_on_hover: true,
            countdown_sec: 0,
            loop_playback: false,
            show_guide: true,
            show_progress: true,
            show_in_bar: false,
            bar_style: BarStyle::Percent,
        }
    }
}

impl PrompterSettings {
    pub fn from_env(env: &Env, speed_override: Option<u32>, font_override: Option<u32>) -> Self {
        let base = Self::default();
        let raw_speed: f64 = env.setting("speed");
        let speed = match speed_override {
            Some(v) => v.clamp(SPEED_MIN, SPEED_MAX),
            None if raw_speed > 0.0 => clamp_f64(raw_speed, f64::from(SPEED_MIN), f64::from(SPEED_MAX)).round() as u32,
            None => base.speed,
        };
        let raw_font: f64 = env.setting("fontSize");
        let font_size = match font_override {
            Some(v) => v.clamp(FONT_MIN, FONT_MAX),
            None if raw_font > 0.0 => clamp_f64(raw_font, f64::from(FONT_MIN), f64::from(FONT_MAX)).round() as u32,
            None => base.font_size,
        };
        let line_height_str: String = env.setting("lineHeight");
        let line_height = LineHeightMode::parse(&line_height_str).unwrap_or(base.line_height);
        let raw_lines: u8 = env.setting("visibleLines");
        let visible_lines = if VISIBLE_LINES_OPTIONS.contains(&raw_lines) { raw_lines } else { base.visible_lines };
        let align_str: String = env.setting("align");
        let align = TextAlignMode::parse(&align_str).unwrap_or(base.align);
        let raw_cd: u8 = env.setting("countdownSec");
        let countdown_sec = if COUNTDOWN_OPTIONS.contains(&raw_cd) { raw_cd } else { base.countdown_sec };
        let bar_str: String = env.setting("barStyle");
        let bar_style = BarStyle::parse(&bar_str).unwrap_or(base.bar_style);
        Self {
            speed,
            font_size,
            line_height,
            visible_lines,
            align,
            pause_on_hover: env.setting("pauseOnHover"),
            countdown_sec,
            loop_playback: env.setting("loop"),
            show_guide: env.setting("showGuide"),
            show_progress: env.setting("showProgress"),
            show_in_bar: env.setting("showInBar"),
            bar_style,
        }
    }

    pub fn view_font_size(&self) -> Size {
        match self.font_size {
            0..=14 => Size::S,
            15..=17 => Size::M,
            18..=20 => Size::L,
            _ => Size::Xl,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredScripts {
    pub scripts: Vec<PrompterScript>,
    pub active_id: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sample: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollStepResult {
    pub position_px: f64,
    pub progress: f64,
    pub reached_end: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineSpan {
    pub from_ms: u64,
    pub until_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptTimeline {
    pub lines: Vec<LineSpan>,
    pub total_ms: u64,
    pub distance_px: u32,
    pub truncated: bool,
}

impl ScriptTimeline {
    pub fn timed_lines(&self) -> Vec<TimedLine> {
        self.lines
            .iter()
            .map(|line| timed_line(line.from_ms, line.text.as_str()).until(line.until_ms))
            .collect()
    }
}

pub fn clamp_f64(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() { min } else { value.clamp(min, max) }
}

pub fn clamp_progress(value: f64) -> f64 {
    clamp_f64(value, 0.0, 1.0)
}

pub fn clean_title(value: &str) -> String {
    let mut out = String::with_capacity(value.len().min(MAX_TITLE_CHARS * 4));
    let mut in_break = false;
    for ch in value.chars() {
        if ch == '\r' || ch == '\n' {
            if !in_break {
                out.push(' ');
                in_break = true;
            }
        } else {
            in_break = false;
            out.push(ch);
        }
    }
    out.trim().chars().take(MAX_TITLE_CHARS).collect()
}

pub fn clean_body(value: &str) -> String {
    let mut out = String::with_capacity(value.len().min(MAX_BODY_CHARS * 4));
    let mut chars = value.chars().peekable();
    let mut count = 0;
    while let Some(ch) = chars.next() {
        if count >= MAX_BODY_CHARS {
            break;
        }
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
        count += 1;
    }
    out
}

pub fn normalize_settings(raw: Option<&Map<String, Value>>, base: &PrompterSettings) -> PrompterSettings {
    let Some(obj) = raw else {
        return base.clone();
    };
    let speed = obj
        .get("speed")
        .and_then(Value::as_f64)
        .map_or(base.speed, |n| clamp_f64(n, f64::from(SPEED_MIN), f64::from(SPEED_MAX)).round() as u32);
    let font_size = obj
        .get("fontSize")
        .and_then(Value::as_f64)
        .map_or(base.font_size, |n| clamp_f64(n, f64::from(FONT_MIN), f64::from(FONT_MAX)).round() as u32);
    let line_height = obj
        .get("lineHeight")
        .and_then(Value::as_str)
        .and_then(LineHeightMode::parse)
        .unwrap_or(base.line_height);
    let visible_lines = obj
        .get("visibleLines")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| VISIBLE_LINES_OPTIONS.contains(n))
        .unwrap_or(base.visible_lines);
    let align = obj
        .get("align")
        .and_then(Value::as_str)
        .and_then(TextAlignMode::parse)
        .unwrap_or(base.align);
    let pause_on_hover = obj.get("pauseOnHover").and_then(Value::as_bool).unwrap_or(base.pause_on_hover);
    let countdown_sec = obj
        .get("countdownSec")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| COUNTDOWN_OPTIONS.contains(n))
        .unwrap_or(base.countdown_sec);
    let loop_playback = obj.get("loop").and_then(Value::as_bool).unwrap_or(base.loop_playback);
    let show_guide = obj.get("showGuide").and_then(Value::as_bool).unwrap_or(base.show_guide);
    let show_progress = obj.get("showProgress").and_then(Value::as_bool).unwrap_or(base.show_progress);
    let show_in_bar = obj.get("showInBar").and_then(Value::as_bool).unwrap_or(base.show_in_bar);
    let bar_style = obj
        .get("barStyle")
        .and_then(Value::as_str)
        .and_then(BarStyle::parse)
        .unwrap_or(base.bar_style);
    PrompterSettings {
        speed,
        font_size,
        line_height,
        visible_lines,
        align,
        pause_on_hover,
        countdown_sec,
        loop_playback,
        show_guide,
        show_progress,
        show_in_bar,
        bar_style,
    }
}

pub fn normalize_script(raw: &Value, index: usize, now_ms: u64) -> Option<PrompterScript> {
    let obj = raw.as_object()?;
    let title = obj.get("title").and_then(Value::as_str).map(clean_title).unwrap_or_default();
    let body = obj.get("body").and_then(Value::as_str).map(clean_body).unwrap_or_default();
    if title.is_empty() && body.trim().is_empty() {
        return None;
    }
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| format!("script-{}", index + 1), str::to_owned);
    let updated_at = obj
        .get("updatedAt")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map_or(now_ms, |n| n as u64);
    let title = if title.is_empty() { format!("Script {}", index + 1) } else { title };
    Some(PrompterScript { id, title, body, updated_at })
}

pub fn normalize_stored(raw: &Value, now_ms: u64) -> Option<StoredScripts> {
    let obj = raw.as_object()?;
    let list = obj.get("scripts")?.as_array()?;
    let mut seen = Vec::new();
    let mut scripts = Vec::new();
    for (index, item) in list.iter().enumerate() {
        if scripts.len() >= MAX_SCRIPTS {
            break;
        }
        let Some(entry) = normalize_script(item, index, now_ms) else {
            continue;
        };
        if seen.iter().any(|known| known == &entry.id) {
            continue;
        }
        seen.push(entry.id.clone());
        scripts.push(entry);
    }
    let active_raw = obj.get("activeId").and_then(Value::as_str);
    let active_id = active_raw
        .filter(|id| scripts.iter().any(|item| item.id == *id))
        .map(str::to_owned)
        .or_else(|| scripts.first().map(|item| item.id.clone()));
    let sample = obj.get("sample").and_then(Value::as_bool) == Some(true);
    Some(StoredScripts { scripts, active_id, sample })
}

pub fn move_script(scripts: &[PrompterScript], id: &str, to_index: isize) -> Vec<PrompterScript> {
    let mut next = scripts.to_vec();
    let Some(from) = next.iter().position(|item| item.id == id) else {
        return next;
    };
    if next.len() <= 1 {
        return next;
    }
    let target = to_index.clamp(0, (next.len() - 1) as isize) as usize;
    if from == target {
        return next;
    }
    let moved = next.remove(from);
    next.insert(target, moved);
    next
}

pub fn place_script(scripts: &[PrompterScript], id: &str, before: Option<&str>) -> Vec<PrompterScript> {
    let mut next = scripts.to_vec();
    let Some(from) = next.iter().position(|item| item.id == id) else {
        return next;
    };
    let moved = next.remove(from);
    match before.and_then(|target| next.iter().position(|item| item.id == target)) {
        Some(index) => next.insert(index, moved),
        None => next.push(moved),
    }
    next
}

pub fn active_script<'a>(scripts: &'a [PrompterScript], active_id: Option<&str>) -> Option<&'a PrompterScript> {
    if scripts.is_empty() {
        return None;
    }
    active_id
        .and_then(|id| scripts.iter().find(|item| item.id == id))
        .or_else(|| scripts.first())
}

pub fn viewport_height_px(font_size: u32, line_height: LineHeightMode, visible_lines: u8) -> u32 {
    (f64::from(font_size) * line_height.ratio() * f64::from(visible_lines)).round() as u32 + 20
}

pub fn stage_padding_px(viewport_px: u32) -> (u32, u32) {
    let vp = f64::from(viewport_px);
    ((vp * 0.28).round() as u32, (vp * 0.56).round() as u32)
}

pub fn split_script_lines(body: &str) -> Vec<String> {
    let cleaned = clean_body(body);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    trimmed.split('\n').map(str::to_owned).collect()
}

pub fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2FA1F}'
            | '\u{3040}'..='\u{309F}'
            | '\u{30A0}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{1100}'..='\u{11FF}'
            | '\u{3130}'..='\u{318F}'
            | '\u{AC00}'..='\u{D7AF}'
    )
}

fn is_wide_char(ch: char) -> bool {
    is_cjk_char(ch) || matches!(ch, '\u{3000}'..='\u{303F}' | '\u{FF01}'..='\u{FF60}')
}

pub fn count_script_units(body: &str) -> usize {
    let cleaned = clean_body(body);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let mut cjk = 0usize;
    let mut latin = 0usize;
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if is_cjk_char(ch) {
            cjk += 1;
        } else if ch.is_ascii_alphanumeric() {
            latin += 1;
            while let Some(&next) = chars.peek() {
                if next.is_ascii_alphanumeric() {
                    chars.next();
                } else if matches!(next, '\'' | '\u{2019}' | '-') {
                    let mut lookahead = chars.clone();
                    lookahead.next();
                    if lookahead.peek().is_some_and(char::is_ascii_alphanumeric) {
                        chars.next();
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
    }
    cjk + latin
}

pub fn scroll_duration_sec(distance_px: u32, speed_px_per_sec: u32) -> u32 {
    if distance_px == 0 {
        return 0;
    }
    let speed = speed_px_per_sec.clamp(SPEED_MIN, SPEED_MAX);
    ((f64::from(distance_px) / f64::from(speed)).round() as u32).max(1)
}

fn line_visual_height_px(line: &str, font_size: u32, line_height: LineHeightMode) -> f64 {
    let fs = f64::from(font_size);
    if line.trim().is_empty() {
        return fs * 0.55;
    }
    let row_px = fs * line_height.ratio();
    let mut total_chars = 0usize;
    let mut wide_chars = 0usize;
    for ch in line.chars() {
        total_chars += 1;
        if is_wide_char(ch) {
            wide_chars += 1;
        }
    }
    let width_px = (wide_chars as f64 + (total_chars - wide_chars) as f64 * 0.5) * fs;
    let rows = (width_px / TYPICAL_STAGE_WIDTH).ceil().max(1.0);
    rows * row_px
}

pub fn estimate_scroll_px(body: &str, font_size: u32, line_height: LineHeightMode, visible_lines: u8) -> u32 {
    let lines = split_script_lines(body);
    if lines.is_empty() {
        return 0;
    }
    let fs = f64::from(font_size);
    let mut text_px = (lines.len() - 1) as f64 * fs * 0.35;
    for line in &lines {
        text_px += line_visual_height_px(line, font_size, line_height);
    }
    let viewport_px = viewport_height_px(font_size, line_height, visible_lines);
    let (top, bottom) = stage_padding_px(viewport_px);
    let raw = f64::from(top) + text_px + f64::from(bottom) - f64::from(viewport_px).max(TYPICAL_STAGE_HEIGHT);
    if raw <= 0.0 { 0 } else { raw.round() as u32 }
}

pub fn estimate_duration_sec(body: &str, settings: &PrompterSettings) -> u32 {
    let dist = estimate_scroll_px(body, settings.font_size, settings.line_height, settings.visible_lines);
    scroll_duration_sec(dist, settings.speed)
}

pub fn fits_without_scrolling(body: &str, scroll_seconds: u32) -> bool {
    !body.trim().is_empty() && scroll_seconds == 0
}

pub fn format_duration(seconds: u32) -> String {
    let mins = seconds / 60;
    let secs = seconds % 60;
    format!("{mins}:{secs:02}")
}

pub fn format_percent(progress: f64) -> String {
    let pct = (clamp_progress(progress) * 100.0).round() as u32;
    format!("{pct}%")
}

pub fn step_speed(current: u32, direction: i8) -> u32 {
    let delta = if direction >= 0 { SPEED_STEP } else { -SPEED_STEP };
    (current as i32 + delta).clamp(SPEED_MIN as i32, SPEED_MAX as i32) as u32
}

pub fn step_font_size(current: u32, direction: i8) -> u32 {
    let delta = if direction >= 0 { FONT_STEP } else { -FONT_STEP };
    (current as i32 + delta).clamp(FONT_MIN as i32, FONT_MAX as i32) as u32
}

pub fn advance_scroll(current_px: f64, max_px: f64, speed_px_per_sec: u32, delta_ms: f64, loop_playback: bool) -> ScrollStepResult {
    if max_px <= 0.0 {
        return ScrollStepResult { position_px: 0.0, progress: 0.0, reached_end: true };
    }
    let safe_delta = clamp_f64(delta_ms, 0.0, 250.0);
    let safe_speed = f64::from(speed_px_per_sec.clamp(SPEED_MIN, SPEED_MAX));
    let next_px = current_px.max(0.0) + (safe_speed * safe_delta) / 1000.0;
    if next_px >= max_px {
        if loop_playback {
            let wrapped = next_px % max_px;
            return ScrollStepResult { position_px: wrapped, progress: clamp_progress(wrapped / max_px), reached_end: false };
        }
        return ScrollStepResult { position_px: max_px, progress: 1.0, reached_end: true };
    }
    ScrollStepResult { position_px: next_px, progress: clamp_progress(next_px / max_px), reached_end: false }
}

pub fn build_timeline(body: &str, settings: &PrompterSettings) -> ScriptTimeline {
    let raw_lines = split_script_lines(body);
    if raw_lines.is_empty() {
        return ScriptTimeline::default();
    }
    let distance_px = estimate_scroll_px(body, settings.font_size, settings.line_height, settings.visible_lines);
    let speed = settings.speed.clamp(SPEED_MIN, SPEED_MAX);
    let total_ms = if distance_px == 0 {
        0
    } else {
        ((f64::from(distance_px) / f64::from(speed)) * 1000.0).round().max(1000.0) as u64
    };

    let mut weighted: Vec<(String, f64)> = Vec::new();
    let mut pending_gap = 0.0f64;
    for line in raw_lines {
        let h = line_visual_height_px(&line, settings.font_size, settings.line_height);
        if line.trim().is_empty() {
            pending_gap += h;
        } else {
            weighted.push((line, h + pending_gap));
            pending_gap = 0.0;
        }
    }
    if weighted.is_empty() {
        return ScriptTimeline::default();
    }
    if let Some(last) = weighted.last_mut() {
        last.1 += pending_gap;
    }

    let total_weight: f64 = weighted.iter().map(|(_, w)| *w).sum::<f64>().max(1.0);
    let mut lines = Vec::with_capacity(weighted.len());
    let mut bytes = 0usize;
    let mut truncated = false;
    let mut acc_weight = 0.0f64;
    let count = weighted.len();
    for (idx, (text, weight)) in weighted.into_iter().enumerate() {
        let cost = TIMED_LINE_OVERHEAD + text.len();
        if bytes + cost > MAX_TIMED_BYTES && !lines.is_empty() {
            truncated = true;
            break;
        }
        bytes += cost;
        let from_ms = if total_ms == 0 {
            0
        } else {
            ((acc_weight / total_weight) * total_ms as f64).round() as u64
        };
        acc_weight += weight;
        let until_ms = if total_ms == 0 {
            0
        } else if idx + 1 == count {
            total_ms
        } else {
            ((acc_weight / total_weight) * total_ms as f64).round() as u64
        };
        lines.push(LineSpan { from_ms, until_ms: until_ms.max(from_ms), text });
    }
    ScriptTimeline { lines, total_ms, distance_px, truncated }
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut iter = text.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        match iter.next() {
            Some(ch) => out.push(ch),
            None => return out,
        }
    }
    if iter.next().is_some() {
        out.push('…');
    }
    out
}

pub fn sample_scripts(zh: bool, now_ms: u64) -> Vec<PrompterScript> {
    if zh {
        vec![
            PrompterScript {
                id: "sample-intro".to_owned(),
                title: "产品演示开场白".to_owned(),
                body: [
                    "大家好，欢迎来到今天的线上分享。",
                    "在接下来的十分钟里，我会带大家快速体验这个季度的新变化。",
                    "",
                    "首先看第一个亮点：所有高频操作都收进了屏幕顶部的悬浮岛，视线几乎不用离开镜头。",
                    "录屏或者开视频会时，只需要在设置里写好讲稿，点一下播放，文字就会沿着镜头下方平稳滚动。",
                    "",
                    "如果中途想即兴补充两句，把鼠标移到提词区就会自动暂停；移开后无缝继续。",
                    "你也可以随时用滚轮微调位置，或者用下方按钮调整语速和字号。",
                    "",
                    "好的，接下来我们正式进入演示环节，谢谢大家！",
                ]
                .join("\n"),
                updated_at: now_ms,
            },
            PrompterScript {
                id: "sample-standup".to_owned(),
                title: "周会同步提纲".to_owned(),
                body: [
                    "本周重点推进了三件事：",
                    "第一，完成了核心页面的性能排查，帧率稳定在预期范围内。",
                    "第二，整理了用户反馈最多的交互细节，已经合入主干等待测试版验证。",
                    "第三，下周计划聚焦在跨平台真机验收和文档收尾。",
                    "",
                    "目前没有阻塞项，各位如果有需要配合的地方随时叫我。",
                ]
                .join("\n"),
                updated_at: now_ms.saturating_sub(1_000),
            },
        ]
    } else {
        vec![
            PrompterScript {
                id: "sample-intro".to_owned(),
                title: "Product demo intro".to_owned(),
                body: [
                    "Hi everyone, thanks for joining today's walkthrough.",
                    "Over the next few minutes, I'll show you the highlights we shipped this sprint.",
                    "",
                    "First, everything lives right below the notch, so your eyes stay close to the camera while you speak.",
                    "Just write your talking points in settings, press play, and the lines glide smoothly at your own pace.",
                    "",
                    "Need to improvise for a moment? Hover over the script to pause automatically, and move away to resume.",
                    "You can also scroll freely with your wheel or adjust speed and font size right below.",
                    "",
                    "Let's dive into the live demo — thank you!",
                ]
                .join("\n"),
                updated_at: now_ms,
            },
            PrompterScript {
                id: "sample-standup".to_owned(),
                title: "Weekly update outline".to_owned(),
                body: [
                    "Three quick updates from this week:",
                    "First, we wrapped up the layout pass and verified smooth rendering across dark and light themes.",
                    "Second, we addressed the top feedback items and merged them ahead of the beta cut.",
                    "Third, next week's focus is cross-platform verification and final polish.",
                    "",
                    "No blockers on my side — happy to take any questions.",
                ]
                .join("\n"),
                updated_at: now_ms.saturating_sub(1_000),
            },
        ]
    }
}
