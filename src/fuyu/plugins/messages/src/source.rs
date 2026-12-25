use fuyu_system_desktop::apps::App;
use fuyu_system_integration::notify::{Rule, Sender};
use serde::{Deserialize, Serialize};

pub const MOST_PICKED: usize = 50;
const LONGEST_ID: usize = 256;
const OWN: &str = "com.tixxin.fuyu";

#[derive(Clone, Copy)]
pub enum Match {
    Id,
    Start,
    Part,
    Name,
}

use Match::{Id, Name, Part, Start};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flash {
    Never,
    Once,
    AfterQuiet,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sees {
    Words,
    Mentions,
    Hint,
}

pub struct Spec {
    pub id: &'static str,
    pub rules: &'static [(Match, &'static str)],
    pub exes: &'static [&'static str],
    pub names: &'static [&'static str],
    pub protocol: &'static str,
    pub bundles: &'static [&'static str],
    pub flash: Flash,
    pub sees: Sees,
    pub hides_in_tray: bool,
}

pub const SOURCES: [Spec; 10] = [
    Spec {
        id: "qq",
        rules: &[(Id, "QQ")],
        exes: &["QQ.exe"],
        names: &["QQ"],
        protocol: "",
        bundles: &["com.tencent.qq"],
        flash: Flash::Never,
        sees: Sees::Words,
        hides_in_tray: true,
    },
    Spec {
        id: "wechat",
        rules: &[],
        exes: &["Weixin.exe", "WeChat.exe"],
        names: &["微信", "WeChat", "Weixin"],
        protocol: "",
        bundles: &["com.tencent.xinWeChat"],
        flash: Flash::AfterQuiet,
        sees: Sees::Hint,
        hides_in_tray: true,
    },
    Spec {
        id: "telegram",
        rules: &[
            (Start, "Telegram.TelegramDesktop"),
            (Start, "TelegramMessengerLLP.TelegramDesktop"),
            (Name, "Telegram"),
            (Name, "Telegram Desktop"),
            (Name, "Telegram Messenger"),
        ],
        exes: &["Telegram.exe"],
        names: &["Telegram", "Telegram Desktop"],
        protocol: "tg://",
        bundles: &["ru.keepcoder.Telegram", "com.tdesktop.Telegram"],
        flash: Flash::Once,
        sees: Sees::Hint,
        hides_in_tray: false,
    },
    Spec {
        id: "discord",
        rules: &[
            (Start, "com.squirrel.Discord"),
            (Start, "DiscordInc.Discord"),
            (Id, "Discord"),
            (Name, "Discord"),
            (Name, "Discord PTB"),
            (Name, "Discord Canary"),
        ],
        exes: &["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"],
        names: &["Discord", "Discord PTB", "Discord Canary"],
        protocol: "discord://",
        bundles: &[
            "com.hnc.Discord",
            "com.hnc.DiscordPTB",
            "com.hnc.DiscordCanary",
        ],
        flash: Flash::Once,
        sees: Sees::Words,
        hides_in_tray: false,
    },
    Spec {
        id: "whatsapp",
        rules: &[
            (Start, "5319275A.WhatsAppDesktop"),
            (Start, "WhatsApp."),
            (Id, "WhatsApp"),
            (Name, "WhatsApp"),
            (Name, "WhatsApp Desktop"),
        ],
        exes: &["WhatsApp.exe", "WhatsApp.Root.exe"],
        names: &["WhatsApp", "WhatsApp Desktop"],
        protocol: "whatsapp://",
        bundles: &["net.whatsapp.WhatsApp"],
        flash: Flash::Once,
        sees: Sees::Words,
        hides_in_tray: false,
    },
    Spec {
        id: "tim",
        rules: &[
            (Id, "Tencent.TIM"),
            (Start, "Tencent.TIM."),
            (Start, "com.tencent.tim"),
            (Id, "TIM"),
            (Name, "TIM"),
        ],
        exes: &["TIM.exe"],
        names: &["TIM"],
        protocol: "",
        bundles: &["com.tencent.tim"],
        flash: Flash::Once,
        sees: Sees::Hint,
        hides_in_tray: true,
    },
    Spec {
        id: "feishu",
        rules: &[
            (Part, "Feishu"),
            (Id, "Lark"),
            (Start, "Lark."),
            (Part, ".Lark"),
            (Part, "\\Lark"),
            (Part, "/Lark"),
            (Part, "LarkSuite"),
            (Name, "飞书"),
            (Name, "Feishu"),
            (Name, "Lark"),
        ],
        exes: &["Feishu.exe", "Lark.exe"],
        names: &["飞书", "Feishu", "Lark"],
        protocol: "feishu://",
        bundles: &["com.electron.lark", "com.larksuite.larkApp"],
        flash: Flash::Once,
        sees: Sees::Words,
        hides_in_tray: false,
    },
    Spec {
        id: "dingtalk",
        rules: &[
            (Part, "DingTalk"),
            (Part, "钉钉"),
            (Name, "钉钉"),
            (Name, "DingTalk"),
        ],
        exes: &["DingTalk.exe"],
        names: &["钉钉", "DingTalk"],
        protocol: "dingtalk://",
        bundles: &["com.alibaba.DingTalkMac", "com.dingtalk.mac"],
        flash: Flash::Once,
        sees: Sees::Mentions,
        hides_in_tray: false,
    },
    Spec {
        id: "wecom",
        rules: &[
            (Part, "WXWork"),
            (Part, "WeChatWork"),
            (Part, "WeCom"),
            (Part, "企业微信"),
            (Name, "企业微信"),
            (Name, "WeCom"),
            (Name, "WXWork"),
            (Name, "WeChat Work"),
        ],
        exes: &["WXWork.exe"],
        names: &["企业微信", "WeCom"],
        protocol: "wxwork://",
        bundles: &["com.tencent.WeWorkMac"],
        flash: Flash::Once,
        sees: Sees::Hint,
        hides_in_tray: false,
    },
    Spec {
        id: "line",
        rules: &[
            (Start, "NAVER.WIN32_LINE"),
            (Start, "NAVER.LINE"),
            (Start, "jp.naver.line"),
            (Id, "LINE"),
            (Start, "LINE."),
            (Part, "\\LINE\\"),
            (Part, "/LINE/"),
            (Name, "LINE"),
        ],
        exes: &["LINE.exe"],
        names: &["LINE"],
        protocol: "line://",
        bundles: &["jp.naver.line.mac"],
        flash: Flash::Once,
        sees: Sees::Hint,
        hides_in_tray: false,
    },
];

fn rule(&(how, words): &(Match, &str)) -> Rule {
    let words = words.to_owned();
    match how {
        Id => Rule::Id(words),
        Start => Rule::IdStart(words),
        Part => Rule::IdPart(words),
        Name => Rule::Name(words),
    }
}

impl Spec {
    pub fn asks(&self) -> impl Iterator<Item = Rule> + '_ {
        self.rules.iter().map(rule)
    }

    pub fn is_program(&self, app: &App) -> bool {
        let known = if app.file.to_lowercase().ends_with(".app") {
            self.names
        } else {
            self.exes
        };
        app.is_one_of(&owned(known))
    }
}

pub fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

pub fn spec(id: &str) -> Option<&'static Spec> {
    SOURCES.iter().find(|spec| spec.id == id)
}

pub fn of_sender(sender: &Sender) -> Option<&'static Spec> {
    SOURCES
        .iter()
        .find(|spec| spec.asks().any(|rule| rule.means(sender)))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picked {
    pub id: String,
    pub name: String,
}

impl Picked {
    pub fn source(&self) -> String {
        format!("app:{}", self.id.to_lowercase())
    }

    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    pub fn is(&self, id: &str) -> bool {
        self.id.to_lowercase() == id.to_lowercase()
    }
}

pub fn can_pick(sender: &Sender) -> bool {
    let id = sender.id.trim();
    !id.is_empty()
        && id.chars().count() <= LONGEST_ID
        && !id
            .chars()
            .any(|letter| letter.is_control() || letter == '"')
        && !id.to_lowercase().starts_with(OWN)
        && of_sender(sender).is_none()
}

pub fn is_repair_test(texts: &[String]) -> bool {
    let has = |wanted: &str| {
        texts
            .iter()
            .skip(1)
            .flat_map(|text| text.lines())
            .any(|line| line.trim() == wanted)
    };
    match texts.first().map(|title| title.trim()) {
        Some("Fuyu QQ notification diagnostic" | "FocuSD QQ notification diagnostic") => {
            has("Local channel test; this is not a chat message.")
        }
        Some("FocuSD QQ 通知诊断") => has("这是本机通道测试，不是聊天消息。"),
        _ => false,
    }
}
