use std::{collections::BTreeSet, sync::{Mutex, PoisonError}};

use app_shell_settings::SecretError;
use fuyu_api::{Setting, SettingKind};
use serde_json::json;

use super::{setting, words};

pub(super) const MORE: [(&str, &str); 26] = [
    ("音乐", "Music"),
    ("歌词", "Lyrics"),
    ("待办", "To-dos"),
    ("日历", "Calendar"),
    ("天气", "Weather"),
    ("笔记", "Notes"),
    ("翻译", "Translation"),
    ("提词器", "Teleprompter"),
    ("下班倒计时", "Off-work countdown"),
    (
        "外接硬盘和移动存储",
        "External storage and removable drives",
    ),
    ("SSH 主机和隧道", "SSH hosts and tunnels"),
    ("截图图床", "Image host"),
    ("手机推送", "Phone push"),
    ("健康提醒", "Health reminders"),
    ("保持唤醒", "Keep awake"),
    ("AI 用量", "AI usage"),
    ("AI 会话", "AI sessions"),
    ("AI 会话历史", "AI session history"),
    ("本机接口", "Local API"),
    ("设备", "Devices"),
    ("股票", "Stocks"),
    ("世界时钟", "World clock"),
    ("计算器", "Calculator"),
    ("词典", "Dictionary"),
    ("邮件", "Mail"),
    ("窗口吸附", "Window snapping"),
];

fn with(mut field: Setting, extra: &[(&str, serde_json::Value)]) -> Setting {
    field.extra.extend(extra.iter().map(|(key, value)| ((*key).to_owned(), value.clone())));
    field
}

pub(super) fn settings(at: usize) -> Vec<Setting> {
    let sound = setting("sound", SettingKind::Toggle, words("提示音", "Play a sound"), json!(true));
    if at != 10 {
        return vec![sound];
    }
    let filled = [("validate", json!("non-empty"))];
    let mut port = setting("port", SettingKind::Number, words("端口", "Port"), json!(22));
    (port.min, port.max) = (Some(1.0), Some(65535.0));
    let mut way = setting("way", SettingKind::Choice, words("怎么连", "Connect by"), json!("shell"));
    way.options = vec![json!({"value": "shell", "zh": "终端", "en": "Terminal"}), json!({"value": "tunnel", "zh": "隧道", "en": "Tunnel"})];
    let columns = [
        setting("id", SettingKind::Text, words("编号", "ID"), json!("")),
        with(setting("name", SettingKind::Text, words("名字", "Name"), json!("")), &filled),
        with(setting("host", SettingKind::Text, words("地址", "Address"), json!("")), &filled),
        port,
        way,
    ];
    let mut hosts = with(setting("hosts", SettingKind::List, words("主机", "Hosts"), json!([
        {"id": "a", "name": "机房", "host": "10.0.0.8", "port": 22, "way": "shell"},
        {"id": "b", "name": "家里", "host": "home.example.com", "port": 2222, "way": "tunnel"},
    ])), &[
        ("item_fields", json!(columns)), ("id_key", json!("id")), ("unique_by", json!("name")),
        ("sortable", json!(true)), ("min_items", json!(1)),
    ]);
    hosts.max = Some(4.0);
    let mut key = with(setting("key", SettingKind::Password, words("访问密钥", "Access key"), json!(null)), &[("secret_id", json!("key"))]);
    key.help = Some(words("在服务商的网页上拿", "Get it from your provider"));
    let spare = with(setting("spare", SettingKind::Password, words("备用密钥", "Spare key"), json!(null)), &[("secret_id", json!("spare"))]);
    vec![key, spare, hosts, sound]
}

pub(super) struct Secrets(Mutex<BTreeSet<String>>);

impl Default for Secrets {
    fn default() -> Self {
        Self(Mutex::new(["demo/more-10 key".to_owned()].into()))
    }
}

impl Secrets {
    pub(super) fn has(&self, plugin: &str, key: &str) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).contains(&format!("{plugin} {key}"))
    }

    pub(super) fn keep(&self, plugin: &str, key: &str, secret: Option<&str>) -> Result<(), SecretError> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match secret {
            Some("no") => return Err(SecretError::Locked),
            Some(_) => kept.insert(format!("{plugin} {key}")),
            None => kept.remove(&format!("{plugin} {key}")),
        };
        Ok(())
    }
}
