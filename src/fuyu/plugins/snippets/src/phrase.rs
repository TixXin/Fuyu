use fuyu_contracts_clipboard::snippets::{PREVIEW_CHARS, TEXT_CHARS, TITLE_CHARS};
use serde::{Deserialize, Serialize};

pub const CLIPBOARD: &str = "{clipboard}";
const WEEKDAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Phrase {
    pub id: String,
    pub title: String,
    pub text: String,
    pub changed_at: i64,
}

pub fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

pub fn cleaned(title: &str, text: &str) -> Option<(String, String)> {
    let text = cut(text, TEXT_CHARS);
    if text.trim().is_empty() {
        return None;
    }
    let title = match title.trim() {
        "" => text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim(),
        title => title,
    };
    Some((cut(title, TITLE_CHARS), text))
}

impl Phrase {
    pub fn preview(&self) -> String {
        let mut line = cut(&self.text, PREVIEW_CHARS).replace("\r\n", " ⏎ ").replace('\n', " ⏎ ");
        if self.text.chars().nth(PREVIEW_CHARS).is_some() {
            line.push('…');
        }
        line
    }

    pub fn holds(&self, needle: &str) -> bool {
        needle.is_empty() || format!("{}\n{}", self.title, self.text).to_lowercase().contains(&needle.to_lowercase())
    }
}

pub fn date(local_ms: i64) -> (i64, i64, i64) {
    let days = local_ms.div_euclid(DAY_MS) + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

pub fn clock(local_ms: i64) -> (i64, i64) {
    let minutes = local_ms.rem_euclid(DAY_MS) / 60_000;
    (minutes / 60, minutes % 60)
}

fn hidden(text: &str) -> String {
    text.replace("{{", "\u{0}").replace("}}", "\u{1}")
}

pub fn uses(text: &str) -> usize {
    hidden(text).matches(CLIPBOARD).count()
}

pub fn expand(text: &str, local_ms: i64, clipboard: &str) -> String {
    let (year, month, day) = date(local_ms);
    let (hour, minute) = clock(local_ms);
    let today = format!("{year:04}-{month:02}-{day:02}");
    let now = format!("{hour:02}:{minute:02}");
    let weekday = (local_ms.div_euclid(DAY_MS) + 3).rem_euclid(7);
    let weekday = WEEKDAYS[usize::try_from(weekday).unwrap_or_default()];
    let filled = hidden(text)
        .replace("{datetime}", &format!("{today} {now}"))
        .replace("{date}", &today)
        .replace("{time}", &now)
        .replace("{weekday}", weekday);
    let parts = filled.split(CLIPBOARD).map(|part| part.replace('\u{0}', "{").replace('\u{1}', "}"));
    parts.collect::<Vec<_>>().join(clipboard)
}
