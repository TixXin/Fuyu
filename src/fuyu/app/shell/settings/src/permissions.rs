use std::any::Any;

use app_kit::{
    Lang, Tone,
    form::{Control, Field, Section},
};
use fuyu_system_desktop::permission::{
    ACCESSIBILITY, AUTOMATION, FILES_AND_FOLDERS, KEYCHAIN, MICROPHONE, NOTIFICATIONS, PASTEBOARD,
    SCREEN_RECORDING, State,
};
use gpui::SharedString;

use crate::{Standing, row::{Say, say}};

pub const PREFIX: &str = "permission/";
pub const CHECK: &str = "permissions-check";

pub type Tell = Box<dyn Fn() + Send + Sync>;
pub type Watching = Box<dyn Any + Send>;

pub trait Grants: Send + Sync + 'static {
    fn state(&self, name: &str) -> State;

    fn open(&self, name: &str) -> Result<(), String>;

    fn watch(&self, tell: Tell) -> Watching;
}

struct Row {
    name: &'static str,
    title: Say,
    needed_for: Say,
    after: Say,
}

const fn row(name: &'static str, title: Say, needed_for: Say) -> Row {
    Row {
        name,
        title,
        needed_for,
        after: ("", ""),
    }
}

const ROWS: [Row; 8] = [
    Row {
        name: ACCESSIBILITY,
        title: ("辅助功能", "Accessibility"),
        needed_for: (
            "没有它用不了：自动粘贴、取选中的文字、挑中具体的终端窗口、聊天软件的未读数",
            "Needed to paste for you, read the selected text, pick one terminal window and count unread chat messages",
        ),
        after: (
            "。列表里没有浮屿，就点「+」加上",
            ". If Fuyu is not on the list, add it with +",
        ),
    },
    Row {
        name: SCREEN_RECORDING,
        title: ("屏幕录制", "Screen Recording"),
        needed_for: (
            "没有它用不了：截图、框选翻译、取色",
            "Needed for screenshots, translating part of the screen and picking colors",
        ),
        after: (
            "。列表里没有浮屿，就点「+」加上。允许以后要重开浮屿才生效",
            ". If Fuyu is not on the list, add it with +. After allowing it, reopen Fuyu",
        ),
    },
    row(
        AUTOMATION,
        ("自动化", "Automation"),
        (
            "没有它用不了：控制「音乐」和 Spotify、切换终端标签",
            "Needed to control Music and Spotify and to switch terminal tabs",
        ),
    ),
    Row {
        name: PASTEBOARD,
        title: ("从其他 App 粘贴", "Paste from Other Apps"),
        needed_for: (
            "没有它用不了：剪贴板历史",
            "Needed for the clipboard history",
        ),
        after: (
            "。列表里没有浮屿，就先用一次剪贴板历史，等 macOS 问过再来",
            ". If Fuyu is not on the list, use the clipboard history once so that macOS asks, then come back",
        ),
    },
    row(
        NOTIFICATIONS,
        ("通知", "Notifications"),
        (
            "没有它用不了：岛关着、全屏时的提醒",
            "Needed for reminders while the island is off or an app is full screen",
        ),
    ),
    row(
        KEYCHAIN,
        ("钥匙串", "Keychain"),
        (
            "没有它用不了：读旧版存下的密码",
            "Needed to read the passwords the old version saved",
        ),
    ),
    row(
        FILES_AND_FOLDERS,
        ("文件与文件夹", "Files and Folders"),
        (
            "没有它用不了：读桌面、下载、文稿里的文件",
            "Needed to read files on the Desktop, in Downloads and in Documents",
        ),
    ),
    Row {
        name: MICROPHONE,
        title: ("麦克风", "Microphone"),
        needed_for: (
            "没有它用不了：语音输入、用麦克风录音的插件",
            "Needed for voice input and plugins that record from the microphone",
        ),
        after: (
            "。列表里没有浮屿，就先在插件里录一次音，等 macOS 问过再来",
            ". If Fuyu is not on the list, start a recording in a plugin once so that macOS asks, then come back",
        ),
    },
];

const OPEN_SYSTEM: Say = ("去系统设置", "Open System Settings");
const NOT_ALLOWED: Say = ("现在没有允许。", "Not allowed. ");
const CHECKING: Say = ("正在检查…", "Checking...");

pub fn unasked() -> Vec<Standing> {
    ROWS.iter().map(|row| (row.name, None)).collect()
}

pub fn heard(states: Vec<(&'static str, State)>) -> Vec<Standing> {
    states.into_iter().map(|(name, state)| (name, Some(state))).collect()
}

pub fn asked(grants: &dyn Grants) -> Vec<(&'static str, State)> {
    ROWS.iter()
        .map(|row| (row.name, grants.state(row.name)))
        .filter(|(_, state)| *state != State::NotNeeded)
        .collect()
}

fn field(row: &Row, state: Option<State>, lang: Lang) -> Field {
    let status = |words: Say, tone: Tone| Control::Status {
        text: say(words, lang),
        tone,
    };
    let needed_for = say(row.needed_for, lang);
    let (control, help) = match state {
        None => (status(CHECKING, Tone::Dim), needed_for),
        Some(State::Missing) => {
            let button = Control::Button {
                label: say(OPEN_SYSTEM, lang),
                tone: Tone::Accent,
                confirm: None,
            };
            let before = say(NOT_ALLOWED, lang);
            let after = say(row.after, lang);
            (button, format!("{before}{needed_for}{after}").into())
        }
        Some(State::Granted) => (status(("已允许", "Allowed"), Tone::Good), needed_for),
        _ => {
            let asks = ("用到时系统会问", "macOS asks when needed");
            (status(asks, Tone::Dim), needed_for)
        }
    };
    let key = format!("{PREFIX}{}", row.name);
    let field = Field::new(key, say(row.title, lang), control).help(help);
    if state == Some(State::Missing) { field } else { field.go(say(OPEN_SYSTEM, lang)) }
}

fn check(is_checking: bool, lang: Lang) -> Field {
    let control = if is_checking {
        Control::Status { text: say(CHECKING, lang), tone: Tone::Dim }
    } else {
        Control::Button { label: say(("重新检查", "Check again"), lang), tone: Tone::Plain, confirm: None }
    };
    Field::new(CHECK, say(("权限状态", "Permission status"), lang), control).help(say(
        (
            "在系统设置里改过，这里没跟着变，就重新检查一次",
            "Check again if a change in System Settings does not show here",
        ),
        lang,
    ))
}

pub fn sections(granted: &[Standing], lang: Lang) -> Vec<Section> {
    let fields: Vec<Field> = ROWS
        .iter()
        .filter_map(|row| {
            let (_, state) = granted.iter().find(|(name, _)| *name == row.name)?;
            Some(field(row, *state, lang))
        })
        .collect();
    if fields.is_empty() {
        return Vec::new();
    }
    let is_checking = granted.iter().any(|(_, state)| state.is_none());
    [fields, vec![check(is_checking, lang)]]
        .map(|fields| Section {
            title: SharedString::default(),
            hint: SharedString::default(),
            fields,
        })
        .into()
}
