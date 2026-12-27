use app_kit::{Lang, input::{EditorFocus, editor_focus}};
use app_shell_settings::{Entry, FreshSettings, SettingsLayout, Source};
use fuyu_api::{Manifest, PluginRuntime, Setting, SettingKind, Words};
use gpui::{App, AppContext, Context, InputEvent, KeyUpEvent, Keystroke, Window, WindowHandle};
use serde_json::json;

use super::{Done, Shot, draw};
use crate::demo::Demo;

pub(super) const PAGES: &[&str] = &[
    "behavior", "motion", "language", "crowd", "layout", "parents", "child", "blocks", "fallback",
    "words", "shortcut", "initials", "node", "rust", "clipboard", "show", "platform",
];

fn words(zh: &str, en: &str) -> Words {
    Words::new(zh.into(), en.into())
}

fn toggle(key: &str, zh: &str, en: &str) -> Setting {
    Setting::new(key.into(), SettingKind::Toggle, words(zh, en)).with_default(json!(false))
}

pub(super) fn demo(page: &str) -> Done<Demo> {
    let mut demo = Demo::new(false, page != "node");
    if !matches!(page, "crowd" | "parents" | "child" | "blocks" | "fallback" | "platform") {
        return Ok(demo);
    }
    let base = demo.facts().cards.into_iter().next().ok_or("缺少示例插件 / missing demo plugin")?;
    let mut plugins = (Vec::new(), Vec::new());
    let mut add = |id: &str, title: Words, runtime, settings, blocks| {
        let mut card = base.clone();
        card.plugin = format!("demo/{id}");
        card.title = title;
        card.runtime = runtime;
        card.summary = Words::default();
        let mut manifest = Manifest::new(
            card.plugin.clone(), card.version.clone(), "MIT".into(),
            card.title.clone(), card.summary.clone(), "puzzle".into(),
        );
        manifest.runtime = runtime;
        manifest.settings = settings;
        manifest.settings_blocks = blocks;
        plugins.1.push(Entry::from_manifest(&manifest, Ok(Default::default()), true));
        plugins.0.push(card);
    };
    match page {
        "crowd" => {
            for i in 0..60 {
                let runtime = if i % 2 == 0 { PluginRuntime::Rust } else { PluginRuntime::Node };
                add(&format!("names-{i:02}"), words("语言", "Language"), runtime,
                    vec![toggle("language", "语言", "Language")], vec![]);
            }
        }
        "parents" | "child" => {
            let needs = |mut child: Setting| {
                child.extra.insert("show_if".into(), json!({"key": "sync", "is": true}));
                child
            };
            add("archive", words("归档", "Archive"), PluginRuntime::Node, vec![
                toggle("sync", "自动同步", "Automatic sync"),
                needs(toggle("photos", "同步照片", "Sync photos")),
                needs(toggle("files", "同步文件", "Sync files")),
            ], vec![]);
        }
        "platform" => {
            add("keys", words("输入", "Input"), PluginRuntime::Rust, vec![
                toggle("win", "系统快捷键", "Windows shortcut").with_systems(vec!["windows".into()]),
                toggle("mac", "系统快捷键", "Mac shortcut").with_systems(vec!["macos".into()]),
            ], vec![]);
        }
        _ => {
            if page == "blocks" {
                add("shared", words("存储", "Storage"), PluginRuntime::Rust, vec![], vec![]);
            }
            for (id, owner, runtime, title) in [
                ("cloud", words("云", "Zen"), PluginRuntime::Node, words("云端归档", "Cloud archive")),
                ("star", words("星", "Atlas"), PluginRuntime::Rust, words("本地备份", "Local backup")),
            ] {
                let block = serde_json::from_value(json!({
                    "id": "card", "kind": "note", "title": title, "target": "demo/shared",
                }))?;
                add(id, owner, runtime, vec![], vec![block]);
            }
        }
    }
    demo.fresh_plugins = Some(plugins);
    Ok(demo)
}

pub(super) fn search(shot: Shot, view: &mut FreshSettings, window: &mut Window, cx: &mut Context<FreshSettings>) -> Done<()> {
    if shot.page == "words" {
        if std::env::var_os("FUYU_FIELDS").is_some() {
            println!("{}", view.capture_fields().join("\n"));
        }
        for word in std::env::var("FUYU_FIND")?.split(',') {
            println!("{word}\t{}", view.capture_found(word).into_iter().take(4).collect::<Vec<_>>().join(" | "));
        }
    }
    let (zh, en) = match shot.page {
        "words" => ("字号", "Text size"),
        "behavior" => ("behavior", "behavior"),
        "motion" => ("behaviorMotion", "behaviorMotion"),
        "language" => ("界面语言", "App language"),
        "show" => ("显示浮屿", "Show Fuyu"),
        "crowd" | "layout" => ("语言", "language"),
        "parents" => ("同步", "sync"),
        "child" => ("同步文件", "Sync files"),
        "blocks" | "fallback" => ("Cloud archive", "云端归档"),
        "shortcut" => ("Ctrl+Shift+W", "Ctrl+Shift+W"),
        "initials" => ("jmyy", "jmyy"),
        "node" => ("node 插件", "node plugin"),
        "rust" => ("rust 记录", "rust record"),
        "platform" => ("系统快捷键", "shortcut"),
        "clipboard" => ("剪贴板", "clipboard"),
        _ => return Err("未知场景 / unknown scene".into()),
    };
    let query = if shot.lang == Lang::Zh { zh } else { en };
    view.capture_results(Some(query.into()), window, cx);
    if shot.page == "layout" {
        let mut layout: serde_json::Value = serde_json::from_slice(include_bytes!("../../../live.json"))?;
        layout["menu"] = json!(["look", "home", "behavior", "notices", "shortcuts", "core-plugins", "other-plugins"]);
        layout["more"] = json!(["general", "layout", "wings", "desktop", "tray", "network", "providers", "permissions", "backup", "trouble"]);
        layout["labels"]["look"] = json!(["语言", "Language"]);
        view.arrange(SettingsLayout::parse(&serde_json::to_vec(&layout)?)?, cx);
    }
    Ok(())
}

pub(super) fn press(shown: WindowHandle<FreshSettings>, key: &'static str, cx: &mut App) -> Done<()> {
    for _ in 0..20 {
        if cx.update_window(shown.into(), |_, window, cx| editor_focus(window, cx) == EditorFocus::Filled)? {
            let keystroke = Keystroke::parse(key)?;
            cx.update_window(shown.into(), |_, window, cx| {
                window.dispatch_keystroke(keystroke.clone(), cx);
                window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
            })?;
            return Ok(());
        }
        cx.update_window(shown.into(), |_, window, cx| window.focus_next(cx))?;
        draw(shown, cx)?;
    }
    Err("搜索框没有取得焦点 / could not focus search".into())
}
