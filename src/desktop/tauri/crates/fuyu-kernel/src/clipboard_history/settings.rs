use serde::{Deserialize, Serialize};

use super::{
    note_tags::{normalized_app_names},
    shortcut::{parse_shortcut_binding, ShortcutBinding},
};

pub const DEFAULT_CARD_SECONDS: u32 = 3;
pub const MAX_CARD_SECONDS: u32 = 30;

pub fn normalized_seconds(seconds: u32) -> u32 {
    seconds.min(MAX_CARD_SECONDS)
}

pub const DEFAULT_MAX_ITEMS: usize = 30;

#[cfg(not(target_os = "macos"))]
pub const DEFAULT_SHORTCUT: &str = "Ctrl+Shift+W";
#[cfg(target_os = "macos")]
pub const DEFAULT_SHORTCUT: &str = "Shift+Win+V";

pub const LEGACY_DEFAULT_SHORTCUT: &str = "Ctrl+X";
pub const MIN_MAX_ITEMS: usize = 5;
pub const MAX_MAX_ITEMS: usize = 500;
pub const MAX_NOTE_CHARACTERS: usize = 80;

pub const SECRET_EXPIRY_CHOICES: [u32; 5] = [0, 10, 60, 24 * 60, 7 * 24 * 60];
pub const TEXT_LIMIT_CHOICES: [u32; 4] = [0, 256, 1024, 4096];
const DEFAULT_TEXT_LIMIT_KB: u32 = 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistorySettings {
    pub enabled: bool,
    pub capture_images: bool,
    pub max_items: usize,
    #[serde(default = "default_clipboard_shortcut")]
    pub shortcut: String,
    #[serde(default = "default_true")]
    pub shortcut_enabled: bool,
    #[serde(default)]
    pub open_in: OpenIn,
    #[serde(default)]
    pub popup_position: PopupPosition,
    #[serde(default)]
    pub popup_layout: PopupLayout,
    #[serde(default = "default_true")]
    pub auto_paste: bool,
    #[serde(default = "default_true")]
    pub terminal_image_path: bool,
    #[serde(default)]
    pub retention_days: u32,
    #[serde(default = "default_true")]
    pub skip_sensitive: bool,
    #[serde(default)]
    pub win_v: bool,
    #[serde(default)]
    pub secrets: SecretHandling,
    #[serde(default)]
    pub excluded_apps: Vec<String>,
    #[serde(default = "default_true")]
    pub capture_files: bool,
    #[serde(default = "default_true")]
    pub capture_html: bool,
    #[serde(default = "default_true")]
    pub ocr: bool,
    #[serde(default)]
    pub hide_from_capture: bool,
    #[serde(default)]
    pub link_preview: bool,
    #[serde(default)]
    pub flatten_terminal_commands: bool,
    #[serde(default)]
    pub local_api_read: bool,
    #[serde(default)]
    pub ai_prompts: Vec<AiPrompt>,
    #[serde(default)]
    pub popup_pinned: bool,
    #[serde(default)]
    pub popup_pin_x: Option<i32>,
    #[serde(default)]
    pub popup_pin_y: Option<i32>,
    #[serde(default = "default_copy_card_seconds")]
    pub copy_card_seconds: u32,
    #[serde(default = "default_true")]
    pub pin_favorites: bool,
    #[serde(flatten, default)]
    pub privacy: PrivacySettings,
    #[serde(flatten, default)]
    pub preview: PreviewSettings,
    #[serde(flatten, default)]
    pub windows: WindowSettings,
    #[serde(default)]
    pub storage: HistoryStorage,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryStorage {
    Json,
    #[default]
    Sqlite,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiPrompt {
    pub id: String,
    pub title: String,
    pub prompt: String,
}

const MAX_AI_PROMPTS: usize = 20;
const MAX_AI_PROMPT_TITLE: usize = 24;
const MAX_AI_PROMPT_CHARACTERS: usize = 2_000;

fn normalized_ai_prompts(prompts: &[AiPrompt]) -> Vec<AiPrompt> {
    let mut kept: Vec<AiPrompt> = Vec::new();
    for prompt in prompts {
        let title: String = prompt.title.trim().chars().take(MAX_AI_PROMPT_TITLE).collect();
        let text: String = prompt.prompt.trim().chars().take(MAX_AI_PROMPT_CHARACTERS).collect();
        let id = prompt.id.trim().chars().take(64).collect::<String>();
        if title.is_empty() || text.is_empty() || id.is_empty() || kept.iter().any(|kept| kept.id == id) || kept.len() == MAX_AI_PROMPTS {
            continue;
        }
        kept.push(AiPrompt { id, title, prompt: text });
    }
    kept
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SecretHandling {
    #[default]
    Mask,
    Skip,
    Keep,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardSource {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpenIn {
    #[default]
    Window,
    Island,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PopupPosition {
    #[default]
    Cursor,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PopupLayout {
    #[default]
    Standard,
    Wide,
}

const MAX_RETENTION_DAYS: u32 = 365;

impl Default for ClipboardHistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            capture_images: true,
            max_items: DEFAULT_MAX_ITEMS,
            shortcut: default_clipboard_shortcut(),
            shortcut_enabled: true,
            open_in: OpenIn::Window,
            popup_position: PopupPosition::Cursor,
            popup_layout: PopupLayout::Standard,
            auto_paste: true,
            terminal_image_path: true,
            retention_days: 0,
            skip_sensitive: true,
            win_v: false,
            secrets: SecretHandling::Mask,
            excluded_apps: Vec::new(),
            capture_files: true,
            capture_html: true,
            ocr: true,
            hide_from_capture: false,
            link_preview: false,
            flatten_terminal_commands: false,
            local_api_read: false,
            ai_prompts: Vec::new(),
            popup_pinned: false,
            popup_pin_x: None,
            popup_pin_y: None,
            copy_card_seconds: DEFAULT_CARD_SECONDS,
            pin_favorites: true,
            privacy: PrivacySettings::default(),
            preview: PreviewSettings::default(),
            windows: WindowSettings::default(),
            storage: HistoryStorage::default(),
        }
    }
}

impl ClipboardHistorySettings {
    pub fn normalized(mut self) -> Self {
        self.max_items = self.max_items.clamp(MIN_MAX_ITEMS, MAX_MAX_ITEMS);
        self.retention_days = self.retention_days.min(MAX_RETENTION_DAYS);
        self.copy_card_seconds = normalized_seconds(self.copy_card_seconds);
        self.excluded_apps = normalized_app_names(&self.excluded_apps);
        self.ai_prompts = normalized_ai_prompts(&self.ai_prompts);
        self.privacy = self.privacy.normalized();
        self.preview = self.preview.normalized();
        self.shortcut = parse_shortcut_binding(&self.shortcut)
            .filter(|binding| binding.label != LEGACY_DEFAULT_SHORTCUT)
            .map_or_else(default_clipboard_shortcut, |binding| binding.label);
        self
    }
}


pub fn default_copy_card_seconds() -> u32 {
    DEFAULT_CARD_SECONDS
}

pub fn default_true() -> bool {
    true
}

pub fn default_clipboard_shortcut() -> String {
    DEFAULT_SHORTCUT.to_string()
}

pub fn default_shortcut_binding() -> Option<ShortcutBinding> {
    parse_shortcut_binding(DEFAULT_SHORTCUT)
}


pub const STANDARD_WIDTH: f64 = 420.0;
pub const MIN_WIDTH: f64 = 320.0;
pub const MIN_HEIGHT: f64 = 240.0;
pub const MEDIUM_WIDTH_SHARE: f64 = 0.6;
pub const MEDIUM_HEIGHT_SHARE: f64 = 0.75;
pub const MAX_CUSTOM: u32 = 16_384;


#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewSize {
    #[default]
    Standard,
    Medium,
    Full,
    Custom,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PreviewSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_size: Option<PreviewSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_height: Option<u32>,
}

impl PreviewSettings {
    pub fn normalized(mut self) -> Self {
        self.preview_width = self.preview_width.map(|width| width.clamp(MIN_WIDTH as u32, MAX_CUSTOM));
        self.preview_height = self.preview_height.map(|height| height.clamp(MIN_HEIGHT as u32, MAX_CUSTOM));
        if self.preview_size == Some(PreviewSize::Custom) && self.custom().is_none() {
            self.preview_size = Some(PreviewSize::Standard);
        }
        self
    }

    pub fn size(&self) -> PreviewSize {
        self.preview_size.unwrap_or_default()
    }

    pub fn custom(&self) -> Option<(u32, u32)> {
        Some((self.preview_width?, self.preview_height?))
    }

    pub fn set_size(&mut self, size: PreviewSize) {
        self.preview_size = Some(size);
    }

    pub fn set_custom(&mut self, width: u32, height: u32) {
        self.preview_size = Some(PreviewSize::Custom);
        self.preview_width = Some(width.clamp(MIN_WIDTH as u32, MAX_CUSTOM));
        self.preview_height = Some(height.clamp(MIN_HEIGHT as u32, MAX_CUSTOM));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrivacySettings {
    pub forget_cleared: bool,
    pub secret_expiry_minutes: u32,
    pub max_text_kb: u32,
    pub record_remote: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            forget_cleared: true,
            secret_expiry_minutes: 0,
            max_text_kb: DEFAULT_TEXT_LIMIT_KB,
            record_remote: true,
        }
    }
}

impl PrivacySettings {
    pub fn normalized(mut self) -> Self {
        if !SECRET_EXPIRY_CHOICES.contains(&self.secret_expiry_minutes) {
            self.secret_expiry_minutes = nearest(&SECRET_EXPIRY_CHOICES, self.secret_expiry_minutes);
        }
        if !TEXT_LIMIT_CHOICES.contains(&self.max_text_kb) {
            self.max_text_kb = nearest(&TEXT_LIMIT_CHOICES[1..], self.max_text_kb);
        }
        self
    }

    pub fn forget_cleared(&self) -> bool {
        self.forget_cleared
    }

    pub fn record_remote(&self) -> bool {
        self.record_remote
    }

    pub fn max_text_bytes(&self) -> usize {
        self.max_text_kb as usize * 1024
    }
}

fn nearest(choices: &[u32], value: u32) -> u32 {
    choices
        .iter()
        .copied()
        .min_by_key(|choice| choice.abs_diff(value))
        .unwrap_or(value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowSettings {
    pub prewarm_window: bool,
}

pub const PREWARM_BY_DEFAULT: bool = cfg!(windows);

impl Default for WindowSettings {
    fn default() -> Self {
        Self { prewarm_window: PREWARM_BY_DEFAULT }
    }
}


#[cfg(test)]
mod tests {
    use super::{normalized_ai_prompts, AiPrompt, MAX_AI_PROMPTS};
    use crate::clipboard_history::note_tags::split_note_tags;

    #[test]
    fn ai_prompts_need_a_title_and_text_and_stay_few() {
        let prompt = |id: &str, title: &str, text: &str| AiPrompt { id: id.into(), title: title.into(), prompt: text.into() };
        let kept = normalized_ai_prompts(&[prompt("a", " 邮件 ", " 改成正式邮件 "), prompt("a", "dup", "x"), prompt("b", "", "x"), prompt("c", "t", "  ")]);
        assert_eq!(kept, [prompt("a", "邮件", "改成正式邮件")]);
        let many: Vec<AiPrompt> = (0..30).map(|index| prompt(&index.to_string(), "t", "x")).collect();
        assert_eq!(normalized_ai_prompts(&many).len(), MAX_AI_PROMPTS);
    }

    #[test]
    fn notes_give_their_hash_words_as_tags() {
        let (note, tags) = split_note_tags("#Work  meeting link #ops #work ＃周报");
        assert_eq!(note, "meeting link");
        assert_eq!(tags, ["Work", "ops", "周报"]);
        assert_eq!(split_note_tags("# alone"), ("# alone".to_string(), Vec::<String>::new()));
    }
}
