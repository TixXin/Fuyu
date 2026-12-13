use serde::Serialize;
use serde_json::Value;

use super::market_link;

pub const APPROVALS_FILE_NAME: &str = "plugin-link-approvals.json";
pub const APPROVALS_CHANGED_EVENT: &str = "plugin-link-approvals-changed";
pub const URI_OPEN_METHOD: &str = "uriOpen";
const MAX_LINK_LENGTH: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLink {
    pub url: String,
    pub plugin: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    NotInstalled,
    Disabled,
    Unavailable,
    BadLink,
    NotListening,
    HostDown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct HostLinkApprovalClear {
    pub cleared: bool,
}

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.starts_with('.')
        && !segment.contains("..")
        && segment.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '~' | '-'))
}

pub fn parse_plugin_link(link: &str) -> Option<PluginLink> {
    if link.len() > MAX_LINK_LENGTH || link.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return None;
    }
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(market_link::SCHEME) {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or(rest);
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    let mut parts = path.split('/');
    let (authority, scope, name) = (parts.next()?, parts.next()?, parts.next()?);
    if !authority.eq_ignore_ascii_case("plugin") || scope.starts_with('@') {
        return None;
    }
    let plugin = market_link::package_name(scope, name)?;
    let tail: Vec<&str> = parts.collect();
    let tail = match tail.split_last() {
        Some((&"", before)) => before,
        _ => tail.as_slice(),
    };
    if !tail.iter().all(|segment| valid_segment(segment)) {
        return None;
    }
    let mut url = format!("fuyu://plugin/{scope}/{name}");
    if !tail.is_empty() {
        url.push('/');
        url.push_str(&tail.join("/"));
    }
    if let Some(query) = query.filter(|query| !query.is_empty()) {
        url.push('?');
        url.push_str(query);
    }
    Some(PluginLink { url, plugin })
}

fn is_plugin_link(link: &str) -> bool {
    link.split_once("://").is_some_and(|(scheme, rest)| {
        scheme.eq_ignore_ascii_case(market_link::SCHEME) && rest.split(['/', '?', '#']).next().is_some_and(|authority| authority.eq_ignore_ascii_case("plugin"))
    })
}

pub fn find_in_args<I, S>(args: I) -> Option<Option<PluginLink>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().find(|arg| is_plugin_link(arg.as_ref())).map(|arg| parse_plugin_link(arg.as_ref()))
}

pub fn split_opened_urls(urls: &[reqwest::Url]) -> (Option<Option<PluginLink>>, Vec<reqwest::Url>) {
    let mut found = None;
    let mut rest = Vec::new();
    for url in urls {
        if !is_plugin_link(url.as_str()) {
            rest.push(url.clone());
        } else if found.is_none() {
            found = Some(parse_plugin_link(url.as_str()));
        }
    }
    (found, rest)
}

pub fn notice_of(status: &str) -> Option<Notice> {
    match status {
        "ok" | "delivered" => None,
        "not-installed" => Some(Notice::NotInstalled),
        "disabled" => Some(Notice::Disabled),
        "unavailable" => Some(Notice::Unavailable),
        "not-listening" => Some(Notice::NotListening),
        _ => Some(Notice::BadLink),
    }
}

pub fn chinese(locale: &str) -> bool {
    locale.starts_with("zh")
}

pub fn confirm_text(locale: &str, name: &str, url: &str) -> (String, String, String, String) {
    if chinese(locale) {
        (
            "打开插件链接".to_owned(),
            format!("有个链接要交给插件「{name}」处理：\n\n{url}\n\n只在你信任这个链接的来源时打开。允许后，以后指向这个插件的链接不再询问，可以在插件详情里撤销。"),
            "打开".to_owned(),
            "取消".to_owned(),
        )
    } else {
        (
            "Open a plugin link".to_owned(),
            format!("A link wants the plugin \u{201c}{name}\u{201d} to handle it:\n\n{url}\n\nOpen it only if you trust where the link came from. Once you allow it, later links to this plugin open without asking; you can take that back in the plugin's details."),
            "Open".to_owned(),
            "Cancel".to_owned(),
        )
    }
}

pub fn notice_text(locale: &str, notice: Notice, name: &str) -> String {
    let zh = chinese(locale);
    match (notice, zh) {
        (Notice::NotInstalled, true) => format!("没有安装插件 {name}，打不开这个链接。"),
        (Notice::NotInstalled, false) => format!("The plugin {name} is not installed, so this link cannot open."),
        (Notice::Disabled, true) => format!("插件「{name}」已停用，打不开这个链接。先在设置的插件页把它打开。"),
        (Notice::Disabled, false) => format!("The plugin \u{201c}{name}\u{201d} is turned off, so this link cannot open. Turn it on in Settings > Plugins first."),
        (Notice::Unavailable, true) => format!("插件「{name}」现在加载不了，打不开这个链接。"),
        (Notice::Unavailable, false) => format!("The plugin \u{201c}{name}\u{201d} cannot load right now, so this link cannot open."),
        (Notice::NotListening, true) => format!("插件「{name}」没有处理这个链接。"),
        (Notice::NotListening, false) => format!("The plugin \u{201c}{name}\u{201d} did not handle this link."),
        (Notice::BadLink, true) => "这个插件链接的格式不对，浮屿没有打开它。".to_owned(),
        (Notice::BadLink, false) => "This plugin link is malformed, so Fuyu did not open it.".to_owned(),
        (Notice::HostDown, true) => "插件平台还没准备好，没能打开这个链接，稍后再试一次。".to_owned(),
        (Notice::HostDown, false) => "The plugin platform is not ready yet, so the link did not open. Try again in a moment.".to_owned(),
    }
}

pub fn display_name(reply: &Value, locale: &str, fallback: &str) -> String {
    let names = reply.get("displayName");
    let pick = |key: &str| names.and_then(|names| names.get(key)).and_then(Value::as_str).filter(|name| !name.trim().is_empty());
    let (first, second) = if chinese(locale) { ("zh-CN", "en") } else { ("en", "zh-CN") };
    pick(first).or_else(|| pick(second)).unwrap_or(fallback).to_owned()
}

pub fn authorize_window(label: &str) -> Result<(), String> {
    if label == "settings" || label == "main" {
        Ok(())
    } else {
        Err("This window is not allowed to manage plugin link approvals.".to_owned())
    }
}

#[cfg(test)]
#[path = "plugin_link_tests.rs"]
mod tests;
