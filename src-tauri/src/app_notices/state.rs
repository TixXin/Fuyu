#![cfg_attr(not(any(windows, test)), allow(dead_code))]

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[cfg(any(windows, test))]
use crate::toast_notifications::{ToastApp, ToastItem};
use crate::user_error::UserError;

pub(crate) const APPS_KEY: &str = "apps";
pub(crate) const MAX_SELECTED: usize = 50;
const MAX_ID_CHARS: usize = 256;
const MAX_NAME_CHARS: usize = 80;
const MAX_TITLE_CHARS: usize = 120;
const MAX_BODY_CHARS: usize = 300;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SelectedApp {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum AppNoticesStatus {
    Disabled,
    Waiting,
    Listening,
    PermissionDenied,
    PermissionRequired,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeApp {
    pub id: String,
    pub name: String,
    pub covered_by: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppNoticesState {
    pub status: AppNoticesStatus,
    pub error: Option<UserError>,
    pub apps: Vec<NoticeApp>,
}

impl Default for AppNoticesState {
    fn default() -> Self {
        Self {
            status: AppNoticesStatus::Disabled,
            error: None,
            apps: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppNotice {
    pub id: String,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    pub icon: Option<String>,
}

pub(crate) fn valid_app_id(id: &str) -> bool {
    let trimmed = id.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= MAX_ID_CHARS
        && !trimmed.chars().any(|c| c.is_control() || c == '"')
}

pub(crate) fn selected_apps(config: &Map<String, Value>) -> Vec<SelectedApp> {
    let Some(Value::String(text)) = config.get(APPS_KEY) else {
        return Vec::new();
    };
    let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for entry in entries {
        let Ok(app) = serde_json::from_value::<SelectedApp>(entry) else {
            continue;
        };
        let id = app.id.trim().to_owned();
        if !valid_app_id(&id) || !seen.insert(id.to_lowercase()) {
            continue;
        }
        let name = app.name.trim().chars().take(MAX_NAME_CHARS).collect();
        apps.push(SelectedApp { id, name });
        if apps.len() == MAX_SELECTED {
            break;
        }
    }
    apps
}

pub(crate) fn is_selected(selected: &[SelectedApp], id: &str) -> bool {
    selected.iter().any(|app| app.id.eq_ignore_ascii_case(id))
}

#[derive(Default)]
pub(crate) struct Arrivals {
    baseline: Option<HashSet<(u32, i64)>>,
}

#[cfg(any(windows, test))]
impl Arrivals {
    pub(crate) fn reset(&mut self) {
        self.baseline = None;
    }

    pub(crate) fn take_new(&mut self, items: Vec<ToastItem>) -> Vec<ToastItem> {
        let current: HashSet<(u32, i64)> = items.iter().map(|item| (item.id, item.ticks)).collect();
        let fresh = match &self.baseline {
            None => Vec::new(),
            Some(previous) => {
                let mut fresh: Vec<ToastItem> = items
                    .into_iter()
                    .filter(|item| !previous.contains(&(item.id, item.ticks)))
                    .collect();
                fresh.sort_by_key(|item| (item.created_at, item.id));
                fresh
            }
        };
        self.baseline = Some(current);
        fresh
    }
}

#[cfg(any(windows, test))]
pub(crate) fn notice_from(item: &ToastItem, selected: &[SelectedApp], icon: Option<String>) -> AppNotice {
    let app_name = [item.app.display_name.trim()]
        .into_iter()
        .chain(
            selected
                .iter()
                .filter(|app| app.id.eq_ignore_ascii_case(&item.app.aumid))
                .map(|app| app.name.trim()),
        )
        .find(|name| !name.is_empty())
        .unwrap_or(item.app.aumid.as_str())
        .to_owned();
    let mut texts = item.texts.iter().map(|text| text.trim()).filter(|text| !text.is_empty());
    let title = texts.next().unwrap_or(app_name.as_str()).chars().take(MAX_TITLE_CHARS).collect();
    let body = texts.collect::<Vec<_>>().join("\n").chars().take(MAX_BODY_CHARS).collect();
    AppNotice {
        id: format!("{}:{}:{}", item.app.aumid, item.id, item.ticks),
        app_id: item.app.aumid.clone(),
        app_name,
        title,
        body,
        created_at: item.created_at,
        icon,
    }
}

#[cfg(any(windows, test))]
pub(crate) fn notice_apps(recent: Vec<ToastApp>, covered_by: impl Fn(&ToastApp) -> Option<&'static str>) -> Vec<NoticeApp> {
    recent
        .into_iter()
        .filter(|app| valid_app_id(&app.aumid))
        .map(|app| NoticeApp {
            covered_by: covered_by(&app),
            name: app.display_name.trim().chars().take(MAX_NAME_CHARS).collect(),
            id: app.aumid,
        })
        .collect()
}
