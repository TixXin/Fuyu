use app_kernel::Allowed;
use app_kit::{
    Lang, Tone,
    form::{Control, Field},
};
use gpui::SharedString;

use crate::Word;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Host,
    Local,
    Folder,
    Database,
    Scheme,
}

impl Kind {
    const ALL: [Self; 5] = [
        Self::Host,
        Self::Local,
        Self::Folder,
        Self::Database,
        Self::Scheme,
    ];

    const fn tag(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Local => "local",
            Self::Folder => "folder",
            Self::Database => "database",
            Self::Scheme => "scheme",
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Press {
    Allow(String),
    Forbid(String, Allowed),
}

pub fn pressed(key: &str) -> Option<Press> {
    let mut words = key.splitn(4, ' ');
    match words.next()? {
        "allow" => Some(Press::Allow(words.next()?.to_owned())),
        "forbid" => {
            let plugin = words.next()?.to_owned();
            let tag = words.next()?;
            let kind = Kind::ALL.into_iter().find(|kind| kind.tag() == tag)?;
            Some(Press::Forbid(plugin, one(kind, words.next()?)))
        }
        _ => None,
    }
}

pub fn items(allowed: &Allowed) -> Vec<(Kind, String)> {
    let of = |kind, set: &std::collections::BTreeSet<String>| {
        set.iter()
            .map(move |value| (kind, value.clone()))
            .collect::<Vec<_>>()
    };
    let mut all = of(Kind::Host, &allowed.hosts);
    if allowed.local_network {
        all.push((Kind::Local, String::new()));
    }
    all.extend(of(Kind::Folder, &allowed.folders));
    all.extend(of(Kind::Database, &allowed.databases));
    all.extend(of(Kind::Scheme, &allowed.open_schemes));
    all
}

fn one(kind: Kind, value: &str) -> Allowed {
    let mut made = Allowed::default();
    let value = value.to_owned();
    match kind {
        Kind::Host => drop(made.hosts.insert(value)),
        Kind::Local => made.local_network = true,
        Kind::Folder => drop(made.folders.insert(value)),
        Kind::Database => drop(made.databases.insert(value)),
        Kind::Scheme => drop(made.open_schemes.insert(value)),
    }
    made
}

pub fn asked(plugin: &str, asks: &Allowed, lang: Lang) -> Vec<Field> {
    let mut fields: Vec<Field> = items(asks)
        .into_iter()
        .map(|(kind, value)| {
            Field::new(
                format!("ask {plugin} {} {value}", kind.tag()),
                what(kind, &value, lang),
                Control::Status {
                    text: Word::NotYet.shared(lang),
                    tone: Tone::Warn,
                },
            )
        })
        .collect();
    if !fields.is_empty() {
        fields.push(Field::new(
            format!("allow {plugin}"),
            Word::NewAccess.shared(lang),
            Control::Button {
                label: Word::Allow.shared(lang),
                tone: Tone::Accent,
                confirm: None,
            },
        ));
    }
    fields
}

pub fn given(plugin: &str, allowed: &Allowed, lang: Lang) -> Vec<Field> {
    items(allowed)
        .into_iter()
        .map(|(kind, value)| {
            Field::new(
                format!("forbid {plugin} {} {value}", kind.tag()),
                what(kind, &value, lang),
                Control::Button {
                    label: Word::TakeBack.shared(lang),
                    tone: Tone::Plain,
                    confirm: Some(Word::ReallyTakeBack.shared(lang)),
                },
            )
            .help(Word::Allowed.shared(lang))
        })
        .collect()
}

pub fn what(kind: Kind, value: &str, lang: Lang) -> SharedString {
    let value = printable(value);
    match (kind, lang) {
        (Kind::Host, _) if value == "*" => Word::AnySite.shared(lang),
        (Kind::Local, _) => Word::LocalNetwork.shared(lang),
        (Kind::Host, Lang::Zh) => format!("访问网站 {value}").into(),
        (Kind::Host, Lang::En) => format!("Reach {value}").into(),
        (Kind::Folder, Lang::Zh) => format!("读写文件夹 {value}").into(),
        (Kind::Folder, Lang::En) => format!("Read and write the folder {value}").into(),
        (Kind::Database, Lang::Zh) => format!("读取数据库 {value}").into(),
        (Kind::Database, Lang::En) => format!("Read the database {value}").into(),
        (Kind::Scheme, Lang::Zh) => format!("打开 {value}: 开头的链接").into(),
        (Kind::Scheme, Lang::En) => format!("Open {value}: links").into(),
    }
}

fn printable(value: &str) -> String {
    value
        .chars()
        .map(|letter| match letter {
            '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => {
                '\u{FFFD}'
            }
            letter if letter.is_control() => '\u{FFFD}',
            letter => letter,
        })
        .collect()
}
