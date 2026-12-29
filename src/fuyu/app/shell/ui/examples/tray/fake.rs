use app_kit::{Lang, Size, Theme, icon::Icon};
use app_shell_core::tray::{Command, Deed};
use app_shell_ui::{
    Standing,
    tray::{Card, Choice, Feature, Page, Switch, TrayHost, TrayState},
};
use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, Window, div};

pub struct Fake(pub Lang);

impl Fake {
    fn say(&self, zh: &'static str, en: &'static str) -> SharedString {
        if self.0 == Lang::Zh { zh } else { en }.into()
    }

    pub fn state(&self) -> TrayState {
        let feature =
            |id: &'static str, name, icon: &'static str, shortcut: &'static str| Feature {
                plugin: id.into(),
                id: "main".into(),
                name,
                icon: icon.into(),
                shortcut: shortcut.into(),
                on: true,
                settings: self.say("工具", "Tools"),
                choices: Vec::new(),
            };
        let page = |key: &'static str, name, icon: &'static str| Page {
            key: key.into(),
            binding: None,
            name,
            icon: icon.into(),
        };
        let card = |plugin: &'static str, title: SharedString| Card {
            plugin: plugin.into(),
            from: title.clone(),
            title,
            standing: Standing::Ready,
            empty: false,
        };
        let command = |id: &str, name: SharedString| Command {
            plugin: "tools".to_owned(),
            id: id.to_owned(),
            name: name.to_string(),
        };
        let mut shoot = feature(
            "shoot",
            self.say("截图", "Screenshot"),
            "scissors",
            "Ctrl+Shift+A",
        );
        shoot.choices = vec![Choice {
            id: "3".into(),
            name: self.say("3 秒", "3 s"),
        }];
        let mut translate = feature("translate", self.say("翻译", "Translate"), "languages", "");
        translate.on = false;
        TrayState {
            version: "9.1.0".into(),
            features: vec![
                shoot,
                feature(
                    "past",
                    self.say("剪贴板", "Clipboard"),
                    "clipboard",
                    "Ctrl+Alt+V",
                ),
                translate,
            ],
            pages: vec![
                page("todo", self.say("待办", "To-dos"), "list-todo"),
                page("notes", self.say("笔记", "Notes"), "notebook-pen"),
                page("calendar", self.say("日历", "Calendar"), "calendar-days"),
                page("files", self.say("文件中转", "File shelf"), "folder"),
            ],
            switches: vec![Switch {
                plugin: "past".into(),
                id: "paused".into(),
                name: self.say("暂停剪贴板记录", "Pause clipboard history"),
                icon: "clipboard-x".into(),
                on: false,
            }],
            quiet: Some(false),
            starts_with_system: Some(true),
            cards: vec![
                card("music", self.say("正在播放", "Now playing")),
                card("weather", self.say("天气", "Weather")),
                card("water", self.say("喝水", "Water")),
                Card {
                    from: self.say("番茄钟", "Pomodoro"),
                    standing: Standing::Stuck,
                    ..card("focus", self.say("今天的专注", "Focus today"))
                },
            ],
            commands: vec![
                command("refresh", self.say("刷新天气", "Refresh the weather")),
                command("drink", self.say("记一杯水", "Log a glass of water")),
            ],
            ..TrayState::default()
        }
    }
}

impl TrayHost for Fake {
    fn deed(&self, deed: Deed, _: &mut App) {
        println!("{deed:?}");
    }

    fn card(&self, plugin: &str, _: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        let (icon, first, second) = match plugin {
            "music" => (
                "music",
                self.say("晴天", "Clear Day"),
                self.say("第一张专辑", "First Album"),
            ),
            "weather" => (
                "cloud-sun",
                self.say("上海 12°", "Shanghai 12°"),
                self.say("多云，晚上有小雨", "Cloudy, light rain tonight"),
            ),
            _ => (
                "droplet",
                self.say("今天 5 杯", "5 glasses today"),
                self.say("还差 3 杯", "3 to go"),
            ),
        };
        div()
            .flex()
            .items_center()
            .gap(theme.space(Size::M))
            .child(Icon::new(icon).size(Size::L))
            .child(
                div().min_w_0().child(div().truncate().child(first)).child(
                    div()
                        .truncate()
                        .text_size(theme.text_size(Size::S))
                        .text_color(theme.colors.dim)
                        .child(second),
                ),
            )
            .into_any_element()
    }
}
