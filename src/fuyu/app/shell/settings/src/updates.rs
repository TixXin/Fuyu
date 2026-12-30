use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Section, Value},
};
use gpui::SharedString;

use crate::row::{Say, say};

pub const CHECK: &str = "update-check";
pub const CHANNEL: &str = "update-channel";
pub const REMINDER_MODE: &str = "update-reminder-mode";
const STABLE: &str = "stable";
const BETA: &str = "beta";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReminderMode {
    #[default]
    Full,
    Quiet,
    Manual,
}

impl ReminderMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Quiet => "quiet",
            Self::Manual => "manual",
        }
    }

    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("quiet") => Self::Quiet,
            Some("manual") => Self::Manual,
            _ => Self::Full,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Idle,
    Checking,
    Downloading(String),
    Ready(String),
    Portable(String),
    Installing(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Last {
    #[default]
    Never,
    Current,
    NotChecked(String),
    NotDownloaded(String),
    NotStarted(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Undone {
    pub version: String,
    pub installed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpdateCategoryKind {
    Added,
    Improved,
    Fixed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateChangeItem {
    pub title: String,
    pub detail: String,
    pub platforms: Vec<String>,
    pub path: String,
    pub default_off: bool,
    pub highlight: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateChangeGroup {
    pub name: String,
    pub items: Vec<UpdateChangeItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCategory {
    pub kind: UpdateCategoryKind,
    pub groups: Vec<UpdateChangeGroup>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateChangelog {
    pub summary: String,
    pub notice: String,
    pub categories: Vec<UpdateCategory>,
    pub known_issues: Vec<String>,
}

impl UpdateChangelog {
    pub fn is_empty(&self) -> bool {
        self.categories.iter().all(|cat| cat.groups.iter().all(|group| group.items.is_empty()))
            && self.summary.trim().is_empty()
            && self.known_issues.is_empty()
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let mut counts = (0, 0, 0);
        for cat in &self.categories {
            let total: usize = cat.groups.iter().map(|group| group.items.len()).sum();
            match cat.kind {
                UpdateCategoryKind::Added => counts.0 += total,
                UpdateCategoryKind::Improved => counts.1 += total,
                UpdateCategoryKind::Fixed => counts.2 += total,
            }
        }
        counts
    }

    pub fn summary_line(&self, lang: Lang) -> String {
        let (added, improved, fixed) = self.counts();
        let mut parts = Vec::new();
        match lang {
            Lang::Zh => {
                if added > 0 { parts.push(format!("{added} 项新功能")); }
                if improved > 0 { parts.push(format!("{improved} 项改进")); }
                if fixed > 0 { parts.push(format!("{fixed} 项修复")); }
            }
            Lang::En => {
                if added > 0 { parts.push(format!("{added} new")); }
                if improved > 0 { parts.push(format!("{improved} improved")); }
                if fixed > 0 { parts.push(format!("{fixed} fixed")); }
            }
        }
        parts.join(" · ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub stage: Stage,
    pub beta: bool,
    pub last: Last,
    pub undone: Option<Undone>,
    pub published_at: Option<String>,
    pub changelog: UpdateChangelog,
    pub skipped: Option<String>,
    pub snoozed: bool,
    pub progress: Option<u8>,
}

pub trait Updater: Send + Sync + 'static {
    fn news(&self) -> News;

    fn pick(&self, version: Option<String>);

    fn take_betas(&self, on: bool) -> Result<(), String>;

    fn skip(&self, _version: Option<String>) -> Result<(), String> {
        Ok(())
    }

    fn snooze(&self, _version: String) {}
}

fn status(words: String, tone: Tone) -> Control {
    Control::Status { text: words.into(), tone }
}

fn filled(words: Say, version: &str, lang: Lang) -> String {
    say(words, lang).replace("{}", version)
}

fn button(label: String) -> Control {
    Control::Button { label: label.into(), tone: Tone::Accent, confirm: None }
}

fn check(news: &News, lang: Lang) -> Field {
    let control = match &news.stage {
        Stage::Idle => button(say(("检查更新", "Check for updates"), lang).into()),
        Stage::Checking => status(say(("正在检查", "Checking"), lang).into(), Tone::Dim),
        Stage::Downloading(version) => status(filled(("正在下载 {}", "Downloading {}"), version, lang), Tone::Dim),
        Stage::Ready(version) => button(filled(("更新到 {} 并重开", "Update to {} and reopen"), version, lang)),
        Stage::Portable(version) => button(filled(("去下载 {}", "Download {}"), version, lang)),
        Stage::Installing(version) => status(filled(("正在安装 {}", "Installing {}"), version, lang), Tone::Dim),
    };
    let help = match &news.stage {
        Stage::Idle if news.last == Last::Current => say(("已经是最新版", "Fuyu is up to date"), lang),
        Stage::Portable(_) => say(
            ("便携版不自己装。下载后盖到程序文件夹里", "A portable copy does not install it. Download it and copy it over this folder"),
            lang,
        ),
        _ => SharedString::default(),
    };
    Field::new(CHECK, say(("新版本", "New version"), lang), control).help(help)
}

fn channel(news: &News, lang: Lang) -> Field {
    let options = vec![
        Opt::new(STABLE, say(("正式版", "Stable"), lang)),
        Opt::new(BETA, say(("测试版", "Beta"), lang)),
    ];
    let value = if news.beta { BETA } else { STABLE };
    let control = Control::Choice { options, value: value.into(), cards: false };
    Field::new(CHANNEL, say(("版本通道", "Channel"), lang), control)
        .default(Value::Text(STABLE.into()))
        .help(say(
            ("测试版更早拿到新功能，也更容易出问题", "Beta gets new things earlier and breaks more often"),
            lang,
        ))
}

fn trouble(news: &News, lang: Lang) -> Option<Field> {
    let (what, why) = if let Some(undone) = &news.undone {
        let why = if undone.installed {
            ("新版本装上了但没能启动，已经换回原来的版本", "The new version did not start, so the old one is back")
        } else {
            ("安装程序没装成，还是原来的版本", "The installer did not finish, so you still have the old version")
        };
        (filled(("没能更新到 {}", "The update to {} failed"), &undone.version, lang), say(why, lang))
    } else {
        let (what, detail) = match &news.last {
            Last::Never | Last::Current => return None,
            Last::NotChecked(detail) => (("没查到更新", "Updates could not be checked"), detail),
            Last::NotDownloaded(detail) => (("新版本没下好", "The new version was not downloaded"), detail),
            Last::NotStarted(detail) => (("没能开始更新", "The update could not start"), detail),
        };
        (say(what, lang).into(), detail.clone().into())
    };
    let title = say(("上次没成的原因", "What went wrong last time"), lang);
    Some(Field::new("update-trouble", title, status(what, Tone::Warn)).help(why))
}

pub fn sections(news: Option<&News>, lang: Lang) -> Vec<Section> {
    let version = status(env!("CARGO_PKG_VERSION").to_owned(), Tone::Plain);
    let current = Field::new("update-version", say(("当前版本", "This version"), lang), version);
    let fields = match news {
        None => vec![current.help(say(("这个版本不会自己更新", "This copy does not update itself"), lang))],
        Some(news) => [Some(current), Some(check(news, lang)), Some(channel(news, lang)), trouble(news, lang)]
            .into_iter()
            .flatten()
            .collect(),
    };
    vec![Section { title: SharedString::default(), hint: SharedString::default(), fields }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(news: Option<&News>) -> Vec<String> {
        sections(news, Lang::En)[0].fields.iter().map(|field| field.key.to_string()).collect()
    }

    #[test]
    fn a_copy_that_does_not_update_only_says_which_version_it_is() {
        assert_eq!(keys(None), ["update-version"]);
    }

    #[test]
    fn what_went_wrong_is_shown_only_when_something_did() {
        let mut news = News::default();
        assert_eq!(keys(Some(&news)), ["update-version", CHECK, CHANNEL]);
        news.last = Last::NotChecked("cannot connect".into());
        assert_eq!(keys(Some(&news)).last().map(String::as_str), Some("update-trouble"));
        news.last = Last::Current;
        news.undone = Some(Undone { version: "9.0.0".into(), installed: true });
        assert_eq!(keys(Some(&news)).len(), 4);
        let channel_field = |beta| {
            let news = News { beta, ..News::default() };
            sections(Some(&news), Lang::En).remove(0).fields.into_iter().find(|field| field.key == CHANNEL).unwrap()
        };
        assert!(!channel_field(false).changed());
        assert!(channel_field(true).changed());
    }
}
