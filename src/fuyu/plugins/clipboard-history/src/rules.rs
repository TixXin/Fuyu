use fuyu_plugin::Env;
use serde_json::Value;

use crate::item::{file_name, program_name};

pub const MAX_TEXT_UNLIMITED: usize = 8 * 1024 * 1024;
pub const MAX_HTML_UNLIMITED: usize = 4 * 1024 * 1024;
const MAX_EXCLUDED: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Secrets {
    Mask,
    Skip,
    Keep,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub enabled: bool,
    pub images: bool,
    pub files: bool,
    pub html: bool,
    pub reads_pictures: bool,
    pub max_items: usize,
    pub retention_days: u32,
    pub secrets: Secrets,
    pub secret_expiry_minutes: u32,
    pub max_text_kb: u32,
    pub excluded: Vec<String>,
    pub remote: bool,
    pub forget_cleared: bool,
    pub card_content: bool,
    pub card_seconds: u32,
    pub card_by_pointer: bool,
    pub pin_favorites: bool,
    pub auto_paste: bool,
    pub terminal_image_path: bool,
    pub flatten_commands: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            enabled: true,
            images: true,
            files: true,
            html: true,
            reads_pictures: true,
            max_items: 30,
            retention_days: 0,
            secrets: Secrets::Mask,
            secret_expiry_minutes: 0,
            max_text_kb: 1024,
            excluded: Vec::new(),
            remote: true,
            forget_cleared: true,
            card_content: false,
            card_seconds: 3,
            card_by_pointer: false,
            pin_favorites: true,
            auto_paste: true,
            terminal_image_path: true,
            flatten_commands: false,
        }
    }
}

fn number(env: &Env, key: &str, otherwise: u32) -> u32 {
    match env.setting::<Option<Value>>(key) {
        Some(Value::Number(number)) => number.as_f64().map_or(otherwise, |n| n.clamp(0.0, 1e9) as u32),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(otherwise),
        _ => otherwise,
    }
}

fn nearest(value: u32, choices: &[u32]) -> u32 {
    choices.iter().copied().min_by_key(|choice| choice.abs_diff(value)).unwrap_or(value)
}

fn excluded(env: &Env) -> Vec<String> {
    let written = match env.setting::<Option<Value>>("excludedApps") {
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Some(Value::String(text)) => text.lines().map(str::to_owned).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let mut names = Vec::new();
    for name in written {
        let name = name.trim().to_lowercase();
        if !name.is_empty() && !names.contains(&name) && names.len() < MAX_EXCLUDED {
            names.push(name);
        }
    }
    names
}

impl Rules {
    pub fn read(env: &Env) -> Self {
        let usual = Self::default();
        let on = |key: &str, otherwise: bool| env.setting::<Option<bool>>(key).unwrap_or(otherwise);
        let max_text = number(env, "maxTextKb", usual.max_text_kb);
        Self {
            enabled: on("enabled", true),
            images: on("captureImages", true),
            files: on("captureFiles", true),
            html: on("captureHtml", true),
            reads_pictures: on("ocr", true),
            max_items: number(env, "maxItems", 30).clamp(5, 500) as usize,
            retention_days: number(env, "retentionDays", 0).min(365),
            secrets: match env.setting::<String>("secrets").as_str() {
                "skip" => Secrets::Skip,
                "keep" => Secrets::Keep,
                _ => Secrets::Mask,
            },
            secret_expiry_minutes: nearest(number(env, "secretExpiryMinutes", 0), &[0, 10, 60, 1440, 10080]),
            max_text_kb: if max_text == 0 { 0 } else { nearest(max_text, &[256, 1024, 4096]) },
            excluded: excluded(env),
            remote: on("recordRemote", true),
            forget_cleared: on("forgetCleared", true),
            card_content: on("copyCardContent", false),
            card_seconds: number(env, "copyCardSeconds", 3).min(30),
            card_by_pointer: env.setting::<String>("copyCardPlace") == "pointer",
            pin_favorites: on("pinFavorites", true),
            auto_paste: on("autoPaste", true),
            terminal_image_path: on("terminalImagePath", true),
            flatten_commands: on("flattenTerminalCommands", false),
        }
    }

    pub fn text_bytes(&self) -> usize {
        match self.max_text_kb {
            0 => MAX_TEXT_UNLIMITED,
            kb => kb as usize * 1024,
        }
    }

    pub fn html_bytes(&self) -> usize {
        match self.max_text_kb {
            0 => MAX_HTML_UNLIMITED,
            kb => kb as usize * 1024,
        }
    }

    pub fn excludes(&self, program_path: &str) -> bool {
        let names = [file_name(program_path), program_name(program_path)].map(str::to_lowercase);
        names.iter().any(|name| !name.is_empty() && self.excluded.contains(name))
    }
}
