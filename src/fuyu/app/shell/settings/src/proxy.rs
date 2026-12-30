use std::net::{IpAddr, Ipv6Addr};

use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Section, Value},
};
use gpui::SharedString;
use serde::{Deserialize, Serialize};

use crate::{
    Word,
    row::{Choice, Say, say},
};

pub const PREFIX: &str = "proxy/";
pub const PASSWORD: &str = "proxy/password";
pub const SAVE: &str = "proxy/save";
const MODE: &str = "mode";
const SCHEME: &str = "scheme";
const HOST: &str = "host";
const PORT: &str = "port";
const USERNAME: &str = "username";
const BYPASS: &str = "bypass";
const LONGEST_HOST: usize = 253;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    System,
    Manual,
    Direct,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyScheme {
    #[default]
    Http,
    Https,
    Socks5,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Proxy {
    pub mode: ProxyMode,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: Option<u16>,
    pub username: String,
    pub bypass: String,
}

#[derive(Clone, PartialEq, Eq)]
pub enum ProxyRoute {
    System,
    Direct,
    Manual { url: String, bypass: String },
}

pub trait ProxyPassword: Send + Sync + 'static {
    fn is_kept(&self) -> bool;

    fn keep(&self, password: Option<&str>) -> Result<(), String>;
}

impl Proxy {
    pub fn route(&self, password: Option<&str>) -> ProxyRoute {
        let port = match (self.mode, self.port) {
            (ProxyMode::Direct, _) => return ProxyRoute::Direct,
            (ProxyMode::Manual, Some(port)) if is_host(&self.host) => port,
            _ => return ProxyRoute::System,
        };
        let scheme = match self.scheme {
            ProxyScheme::Http => "http",
            ProxyScheme::Https => "https",
            ProxyScheme::Socks5 => "socks5",
        };
        let account = match password.filter(|password| !password.is_empty()) {
            _ if self.username.is_empty() => String::new(),
            Some(password) => format!("{}:{}@", escaped(&self.username), escaped(password)),
            None => format!("{}@", escaped(&self.username)),
        };
        let host = &self.host;
        let host = if host.contains(':') {
            format!("[{host}]")
        } else {
            host.clone()
        };
        ProxyRoute::Manual {
            url: format!("{scheme}://{account}{host}:{port}"),
            bypass: self.bypass.clone(),
        }
    }
}

fn escaped(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn is_here(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn is_host(host: &str) -> bool {
    let odd = |letter: char| {
        letter.is_whitespace()
            || letter.is_control()
            || matches!(letter, '/' | '\\' | '?' | '#' | '@' | '%' | '[' | ']')
    };
    !host.is_empty()
        && host.len() <= LONGEST_HOST
        && !host.contains(odd)
        && (!host.contains(':') || host.parse::<Ipv6Addr>().is_ok())
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub mode: ProxyMode,
    scheme: ProxyScheme,
    host: String,
    port: String,
    username: String,
    bypass: String,
}

pub fn drops_credentials(raw: &str) -> bool {
    let trimmed = raw.trim();
    let rest = trimmed
        .split_once("://")
        .map_or(trimmed, |(_, rest)| rest);
    let server = rest.split('/').next().unwrap_or_default();
    server.contains('@')
}

impl Draft {
    pub fn of(kept: &Proxy) -> Self {
        Self {
            mode: kept.mode,
            scheme: kept.scheme,
            host: kept.host.clone(),
            port: kept.port.map(|port| port.to_string()).unwrap_or_default(),
            username: kept.username.clone(),
            bypass: kept.bypass.clone(),
        }
    }

    pub fn drops_credentials(&self) -> bool {
        drops_credentials(&self.host)
    }

    pub fn take(&mut self, key: &str, value: &Value) -> bool {
        let (Some(name), Value::Text(text)) = (key.strip_prefix(PREFIX), value) else {
            return false;
        };
        match name {
            MODE => match MODES.iter().find(|(_, (id, ..))| *id == text.as_ref()) {
                Some((mode, _)) => self.mode = *mode,
                None => return false,
            },
            SCHEME => match SCHEMES.iter().find(|(_, (id, ..))| *id == text.as_ref()) {
                Some((scheme, _)) => self.scheme = *scheme,
                None => return false,
            },
            HOST => self.host = text.to_string(),
            PORT => self.port = text.to_string(),
            USERNAME => self.username = text.to_string(),
            BYPASS => self.bypass = text.to_string(),
            _ => return false,
        }
        true
    }

    #[cfg(test)]
    pub fn checked(&self) -> Result<Proxy, Word> {
        self.checked_keeping(&Proxy::default())
    }

    pub fn checked_keeping(&self, kept: &Proxy) -> Result<Proxy, Word> {
        if self.mode != ProxyMode::Manual {
            return Ok(Proxy {
                mode: self.mode,
                ..kept.clone()
            });
        }
        let (scheme, rest) = match self.host.trim().split_once("://") {
            Some((named, rest)) => match named.to_ascii_lowercase().as_str() {
                "http" => (ProxyScheme::Http, rest),
                "https" => (ProxyScheme::Https, rest),
                "socks" | "socks5" | "socks5h" => (ProxyScheme::Socks5, rest),
                _ => return Err(Word::BadProxyHost),
            },
            None => (self.scheme, self.host.trim()),
        };
        let server = rest.split('/').next().unwrap_or_default();
        let server = server.rsplit_once('@').map_or(server, |(_, server)| server);
        let (host, pasted) = apart(server);
        if !is_host(host) {
            return Err(Word::BadProxyHost);
        }
        let is_pasted = self.host.contains("://");
        let scheme = match scheme {
            ProxyScheme::Https if is_pasted && is_here(host) => ProxyScheme::Http,
            other => other,
        };
        let typed = Some(self.port.trim()).filter(|port| !port.is_empty());
        let port = typed.or(pasted).and_then(|port| port.parse().ok());
        Ok(Proxy {
            mode: self.mode,
            scheme,
            host: host.to_owned(),
            port: Some(port.filter(|port| *port > 0).ok_or(Word::BadProxyPort)?),
            username: self.username.trim().to_owned(),
            bypass: self.bypass.trim().to_owned(),
        })
    }
}

fn apart(server: &str) -> (&str, Option<&str>) {
    if let Some((host, after)) = server
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
    {
        return (host, after.strip_prefix(':'));
    }
    match server.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => (host, Some(port)),
        _ => (server, None),
    }
}

const MODES: [(ProxyMode, Choice); 3] = [
    (
        ProxyMode::System,
        ("system", "跟随系统", "Follow the system"),
    ),
    (ProxyMode::Manual, ("manual", "手动代理", "Manual")),
    (ProxyMode::Direct, ("direct", "不使用代理", "No proxy")),
];

const SCHEMES: [(ProxyScheme, Choice); 3] = [
    (ProxyScheme::Http, ("http", "HTTP", "HTTP")),
    (ProxyScheme::Https, ("https", "HTTPS", "HTTPS")),
    (ProxyScheme::Socks5, ("socks5", "SOCKS5", "SOCKS5")),
];

fn choice<T: Copy + PartialEq>(all: &[(T, Choice)], now: T, lang: Lang) -> Control {
    let picked = all.iter().find(|(one, _)| *one == now);
    Control::Choice {
        options: all
            .iter()
            .map(|(_, (id, zh, en))| Opt::new(*id, say((zh, en), lang)))
            .collect(),
        value: picked.map_or("", |(_, (id, ..))| *id).into(),
        cards: false,
    }
}

fn typed(now: &str, placeholder: Say, lang: Lang) -> Control {
    Control::Text {
        value: now.to_owned().into(),
        placeholder: say(placeholder, lang),
    }
}

fn save(is_new: bool, lang: Lang) -> Field {
    let (title, control) = if is_new {
        let button = Control::Button {
            label: say(("保存并启用", "Save and use"), lang),
            tone: Tone::Accent,
            confirm: None,
        };
        (("改动还没保存", "Not saved yet"), button)
    } else {
        let status = Control::Status {
            text: say(("已保存，正在用", "Saved and in use"), lang),
            tone: Tone::Good,
        };
        (("手动代理", "Manual proxy"), status)
    };
    Field::new(SAVE, say(title, lang), control)
}

fn password(is_kept: Option<bool>, has_name: bool, lang: Lang) -> Field {
    let control = Control::Secret {
        kept: is_kept == Some(true),
        placeholder: say(("没有就空着", "Leave empty if there is none"), lang),
    };
    let help = if has_name && is_kept == Some(false) {
        (
            "已填用户名，但还没存密码。如果需要密码，请重新填一次，点「保存并启用」或按回车保存。",
            "A user name is set but no password is saved. If needed, re-enter the password and click Save and use or press Enter to save it.",
        )
    } else {
        (
            "密码单独存进系统凭据库，不写进设置文件；点「保存并启用」或按回车都会保存",
            "Saved separately in the system's password store, never in the settings file. Saved when you click Save and use or press Enter.",
        )
    };
    let field =
        Field::new(PASSWORD, say(("密码", "Password"), lang), control).help(say(help, lang));
    match is_kept {
        Some(_) => field,
        None => field.blocked(say(
            ("现在还存不了密码", "Passwords cannot be kept yet"),
            lang,
        )),
    }
}

pub fn sections(kept: &Proxy, draft: &Draft, has: Option<bool>, lang: Lang) -> Vec<Section> {
    let key = |name: &str| format!("{PREFIX}{name}");
    let section = |title: Say, fields: Vec<Field>| Section {
        title: say(title, lang),
        hint: SharedString::default(),
        fields,
    };
    let modes = choice(&MODES, draft.mode, lang);
    let mode = Field::new(key(MODE), say(("怎么连网", "Connect through"), lang), modes)
        .help(say(
            (
                "插件和浮屿自己连网都照这里，这台电脑自己的地址不走代理",
                "For Fuyu and its plugins. Addresses on this computer never go through a proxy",
            ),
            lang,
        ))
        .default(Value::Text("system".into()));
    let mut all = vec![section(("网络代理", "Network proxy"), vec![mode])];
    if draft.mode != ProxyMode::Manual {
        return all;
    }
    let row = |name: &str, title: Say, help: Say, control: Control| {
        Field::new(key(name), say(title, lang), control).help(say(help, lang))
    };
    let host_help = if drops_credentials(&draft.host) {
        (
            "链接里的用户名和密码不会自动保存，请在下方「用户名」和「密码」栏重新填写并确认",
            "The user name and password from the link are not saved automatically. Re-enter and confirm them in User name and Password below",
        )
    } else {
        (
            "整条代理链接也可以直接贴进来",
            "You can also paste a whole proxy link",
        )
    };
    all.push(section(
        ("代理服务器", "Proxy server"),
        vec![
            row(
                SCHEME,
                ("协议", "Protocol"),
                ("", ""),
                choice(&SCHEMES, draft.scheme, lang),
            ),
            row(
                HOST,
                ("主机", "Host"),
                host_help,
                typed(&draft.host, ("127.0.0.1", "127.0.0.1"), lang),
            ),
            row(
                PORT,
                ("端口", "Port"),
                ("", ""),
                typed(&draft.port, ("7890", "7890"), lang),
            ),
            row(
                USERNAME,
                ("用户名", "User name"),
                ("代理要登录时才填", "Only if the proxy asks for one"),
                typed(&draft.username, ("", ""), lang),
            ),
            password(has, !draft.username.trim().is_empty(), lang),
            row(
                BYPASS,
                ("不走代理的地址", "Addresses that skip the proxy"),
                (
                    "用逗号隔开，可以写 *.corp.local 这样的通配符",
                    "Separated by commas. Patterns such as *.corp.local work",
                ),
                typed(
                    &draft.bypass,
                    ("*.corp.local, 10.*", "*.corp.local, 10.*"),
                    lang,
                ),
            ),
            save(*draft != Draft::of(kept), lang),
        ],
    ));
    all
}
