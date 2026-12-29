use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Localized {
    pub zh: String,
    pub en: String,
}

impl Localized {
    pub fn same(text: impl Into<String>) -> Self {
        let text = text.into();
        Self { zh: text.clone(), en: text }
    }

    pub fn text(&self, chinese: bool) -> &str {
        if chinese {
            if self.zh.is_empty() { &self.en } else { &self.zh }
        } else if self.en.is_empty() {
            &self.zh
        } else {
            &self.en
        }
    }

    pub fn is_empty(&self) -> bool {
        self.zh.trim().is_empty() && self.en.trim().is_empty()
    }
}

impl<'de> Deserialize<'de> for Localized {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Plain(String),
            Pair {
                #[serde(default)]
                zh: String,
                #[serde(default)]
                en: String,
            },
        }
        match Wire::deserialize(deserializer)? {
            Wire::Plain(text) => Ok(Self::same(text)),
            Wire::Pair { zh, en } => Ok(Self { zh, en }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CategoryKind {
    Added,
    Improved,
    Fixed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangeItem {
    pub title: Localized,
    pub detail: Option<Localized>,
    pub platforms: Vec<String>,
    pub path: Option<Localized>,
    pub shortcut: Option<String>,
    pub default_off: bool,
    pub highlight: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangeGroup {
    pub name: Option<Localized>,
    pub items: Vec<ChangeItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeCategory {
    pub kind: CategoryKind,
    #[serde(default)]
    pub groups: Vec<ChangeGroup>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Changelog {
    pub summary: Option<Localized>,
    pub notice: Option<Localized>,
    pub categories: Vec<ChangeCategory>,
    pub known_issues: Vec<Localized>,
}

impl Changelog {
    pub fn is_empty(&self) -> bool {
        self.categories.iter().all(|category| category.groups.iter().all(|group| group.items.is_empty()))
            && self.summary.as_ref().is_none_or(Localized::is_empty)
            && self.known_issues.is_empty()
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let mut counts = (0, 0, 0);
        for category in &self.categories {
            let total: usize = category.groups.iter().map(|group| group.items.len()).sum();
            match category.kind {
                CategoryKind::Added => counts.0 += total,
                CategoryKind::Improved => counts.1 += total,
                CategoryKind::Fixed => counts.2 += total,
            }
        }
        counts
    }

    pub fn summary_line(&self, chinese: bool) -> String {
        let (added, improved, fixed) = self.counts();
        let mut parts = Vec::new();
        if chinese {
            if added > 0 { parts.push(format!("{added} 项新功能")); }
            if improved > 0 { parts.push(format!("{improved} 项改进")); }
            if fixed > 0 { parts.push(format!("{fixed} 项修复")); }
        } else {
            if added > 0 { parts.push(format!("{added} new")); }
            if improved > 0 { parts.push(format!("{improved} improved")); }
            if fixed > 0 { parts.push(format!("{fixed} fixed")); }
        }
        parts.join(" · ")
    }

    pub fn from_markdown(notes: &str) -> Self {
        let mut out = Self::default();
        let mut current_kind: Option<CategoryKind> = None;
        let mut in_known = false;
        let mut current_group: Option<String> = None;
        let mut seen_english = false;
        for raw in notes.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if line == "---" {
                seen_english = true;
                current_kind = None;
                in_known = false;
                current_group = None;
                continue;
            }
            if seen_english {
                continue;
            }
            if let Some(heading) = line.strip_prefix("### ") {
                let heading = heading.trim();
                current_group = None;
                in_known = false;
                current_kind = match heading {
                    "新功能" | "新增" | "New" | "Added" | "New features" => Some(CategoryKind::Added),
                    "改进" | "优化" | "Improvements" | "Improved" | "Changed" => Some(CategoryKind::Improved),
                    "修复" | "问题修复" | "Fixes" | "Fixed" => Some(CategoryKind::Fixed),
                    "已知问题" | "Known issues" => {
                        in_known = true;
                        None
                    }
                    _ => None,
                };
                continue;
            }
            if let Some(sub) = line.strip_prefix("#### ") {
                let sub = sub.trim();
                if !sub.is_empty() {
                    current_group = Some(sub.to_owned());
                }
                continue;
            }
            if let Some(quote) = line.strip_prefix("> ") {
                let quote = quote.trim();
                if out.summary.is_none() && !quote.is_empty() && current_kind.is_none() && !in_known {
                    out.summary = Some(Localized::same(quote));
                }
                continue;
            }
            let Some(bullet) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) else {
                continue;
            };
            let bullet = bullet.trim();
            if bullet.is_empty() {
                continue;
            }
            if in_known {
                out.known_issues.push(Localized::same(strip_bold(bullet)));
                continue;
            }
            let kind = current_kind.unwrap_or(CategoryKind::Improved);
            let item = parse_item(bullet);
            push_item(&mut out.categories, kind, current_group.as_deref(), item);
        }
        out
    }
}

fn push_item(
    categories: &mut Vec<ChangeCategory>,
    kind: CategoryKind,
    group_name: Option<&str>,
    item: ChangeItem,
) {
    let category = match categories.iter_mut().find(|cat| cat.kind == kind) {
        Some(cat) => cat,
        None => {
            categories.push(ChangeCategory { kind, groups: Vec::new() });
            categories.last_mut().unwrap()
        }
    };
    let group = match category.groups.iter_mut().find(|group| {
        group.name.as_ref().map(|name| name.text(true)) == group_name
    }) {
        Some(group) => group,
        None => {
            category.groups.push(ChangeGroup {
                name: group_name.map(Localized::same),
                items: Vec::new(),
            });
            category.groups.last_mut().unwrap()
        }
    };
    group.items.push(item);
}

fn strip_bold(text: &str) -> String {
    text.replace("**", "")
}

fn extract_platforms(mut text: &str) -> (Vec<String>, &str) {
    let mut platforms = Vec::new();
    loop {
        let trimmed = text.trim_start();
        if let Some(rest) = trimmed.strip_prefix("（Mac）").or_else(|| trimmed.strip_prefix("(Mac)")).or_else(|| trimmed.strip_prefix("（macOS）")).or_else(|| trimmed.strip_prefix("(macOS)")) {
            if !platforms.iter().any(|p| p == "mac") {
                platforms.push("mac".to_owned());
            }
            text = rest;
        } else if let Some(rest) = trimmed.strip_prefix("（Windows）").or_else(|| trimmed.strip_prefix("(Windows)")) {
            if !platforms.iter().any(|p| p == "win") {
                platforms.push("win".to_owned());
            }
            text = rest;
        } else {
            return (platforms, trimmed);
        }
    }
}

fn parse_item(bullet: &str) -> ChangeItem {
    let (platforms, rest) = extract_platforms(bullet);
    let (title, detail) = if let Some(after) = rest.strip_prefix("**")
        && let Some((head, tail)) = after.split_once("**")
    {
        let tail = tail.trim_start().trim_start_matches(['：', ':']).trim();
        let detail = (!tail.is_empty()).then(|| Localized::same(tail));
        (head.trim().to_owned(), detail)
    } else if let Some((head, tail)) = rest.split_once('：').or_else(|| rest.split_once(": ")) {
        let tail = tail.trim();
        let detail = (!tail.is_empty()).then(|| Localized::same(tail));
        (head.trim().to_owned(), detail)
    } else {
        (rest.to_owned(), None)
    };
    ChangeItem {
        title: Localized::same(title),
        detail,
        platforms,
        ..ChangeItem::default()
    }
}
