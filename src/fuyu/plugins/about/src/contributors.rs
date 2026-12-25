use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{TURN_BYTES, Wait};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::community::{Localized, is_zh, parse_https_url};
use crate::services::Timer;

pub const BUNDLED_JSON: &str = include_str!("../data/contributors.json");
pub const PROJECT_REPO_URL: &str = "https://github.com/TixXin/fuyu";
pub const ISSUES_NEW_URL: &str = "https://github.com/TixXin/fuyu/issues/new";
pub const AVATAR_PALETTE_COUNT: usize = 7;
pub const PACED_THRESHOLD: usize = 2_000;
pub const MAX_EXTERNAL_DATASET_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContributionType {
    Code,
    Design,
    Docs,
    Plugin,
    Test,
    Feedback,
    I18n,
}

impl ContributionType {
    pub const ALL: [Self; 7] = [
        Self::Code,
        Self::Design,
        Self::Docs,
        Self::Plugin,
        Self::Test,
        Self::Feedback,
        Self::I18n,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "code" => Some(Self::Code),
            "design" => Some(Self::Design),
            "docs" => Some(Self::Docs),
            "plugin" => Some(Self::Plugin),
            "test" => Some(Self::Test),
            "feedback" => Some(Self::Feedback),
            "i18n" => Some(Self::I18n),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Design => "design",
            Self::Docs => "docs",
            Self::Plugin => "plugin",
            Self::Test => "test",
            Self::Feedback => "feedback",
            Self::I18n => "i18n",
        }
    }

    pub fn text_key(self) -> &'static str {
        match self {
            Self::Code => "contributors.filterCode",
            Self::Design => "contributors.filterDesign",
            Self::Docs => "contributors.filterDocs",
            Self::Plugin => "contributors.filterPlugin",
            Self::Test => "contributors.filterTest",
            Self::Feedback => "contributors.filterFeedback",
            Self::I18n => "contributors.filterI18n",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterKind {
    #[default]
    All,
    Code,
    Design,
    Docs,
    Plugin,
    Test,
    Feedback,
    I18n,
}

impl FilterKind {
    pub const ALL: [Self; 8] = [
        Self::All,
        Self::Code,
        Self::Design,
        Self::Docs,
        Self::Plugin,
        Self::Test,
        Self::Feedback,
        Self::I18n,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Code => "code",
            Self::Design => "design",
            Self::Docs => "docs",
            Self::Plugin => "plugin",
            Self::Test => "test",
            Self::Feedback => "feedback",
            Self::I18n => "i18n",
        }
    }

    pub fn from_id(raw: &str) -> Self {
        match raw {
            "code" => Self::Code,
            "design" => Self::Design,
            "docs" => Self::Docs,
            "plugin" => Self::Plugin,
            "test" => Self::Test,
            "feedback" => Self::Feedback,
            "i18n" => Self::I18n,
            _ => Self::All,
        }
    }

    pub fn contribution_type(self) -> Option<ContributionType> {
        match self {
            Self::All => None,
            Self::Code => Some(ContributionType::Code),
            Self::Design => Some(ContributionType::Design),
            Self::Docs => Some(ContributionType::Docs),
            Self::Plugin => Some(ContributionType::Plugin),
            Self::Test => Some(ContributionType::Test),
            Self::Feedback => Some(ContributionType::Feedback),
            Self::I18n => Some(ContributionType::I18n),
        }
    }

    pub fn text_key(self) -> &'static str {
        match self {
            Self::All => "contributors.filterAll",
            _ => self.contribution_type().map_or("contributors.filterAll", ContributionType::text_key),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContributorTier {
    Origin,
    Maintainer,
    Core,
    Code,
}

impl ContributorTier {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "origin" => Self::Origin,
            "maintainer" => Self::Maintainer,
            "core" => Self::Core,
            _ => Self::Code,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeContributor {
    pub id: String,
    pub login: String,
    pub tier: ContributorTier,
    pub commits: u64,
    pub issues: u64,
    pub first_date: String,
    pub avatar: Option<String>,
    pub role: Option<Localized>,
    pub summary: Option<Localized>,
    pub types: Vec<ContributionType>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueReporter {
    pub id: String,
    pub login: String,
    pub issues: u64,
    pub first_date: String,
    pub avatar: Option<String>,
    pub summary: Option<Localized>,
    pub types: Vec<ContributionType>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupMember {
    pub id: String,
    pub name: String,
    pub feedback: u64,
    pub first_date: String,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContributorBot {
    pub id: String,
    pub name: String,
    pub role: Localized,
    pub desc: Localized,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContributorsStats {
    pub stars: u64,
    pub forks: u64,
    pub official_plugins: u64,
    pub total_commits: u64,
    pub total_issues: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContributorsDataset {
    pub generated_at: String,
    pub stats: ContributorsStats,
    pub code_contributors: Vec<CodeContributor>,
    pub reporters: Vec<IssueReporter>,
    pub group_members: Vec<GroupMember>,
    pub bots: Vec<ContributorBot>,
    pub community: Localized,
}

impl ContributorsDataset {
    pub fn total_people(&self) -> usize {
        self.code_contributors.len() + self.reporters.len() + self.group_members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.total_people() == 0 && self.bots.is_empty()
    }

    pub fn filter_count(&self, filter: FilterKind) -> usize {
        let Some(kind) = filter.contribution_type() else {
            return self.total_people();
        };
        let code = self.code_contributors.iter().filter(|p| p.types.contains(&kind)).count();
        let rep = self.reporters.iter().filter(|r| r.types.contains(&kind)).count();
        let group = if kind == ContributionType::Feedback { self.group_members.len() } else { 0 };
        code + rep + group
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedbackBreakdown {
    pub community_issues: u64,
    pub group_feedback: u64,
    pub total: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryRef {
    Code(usize),
    Reporter(usize),
    Group(usize),
    Bot(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilteredContributors {
    pub origin_count: u32,
    pub code_count: u32,
    pub reporter_count: u32,
    pub group_count: u32,
    pub bot_count: u32,
    pub entries: Vec<EntryRef>,
}

impl FilteredContributors {
    pub fn total(&self) -> u32 {
        u32::try_from(self.entries.len()).unwrap_or(u32::MAX)
    }
}

pub fn bundled_dataset() -> &'static ContributorsDataset {
    static BUNDLED: OnceLock<ContributorsDataset> = OnceLock::new();
    BUNDLED.get_or_init(|| {
        serde_json::from_str::<Value>(BUNDLED_JSON)
            .map(|value| normalize_contributors_dataset(&value))
            .unwrap_or_default()
    })
}

pub fn website_community_url(locale: &str) -> &'static str {
    if is_zh(locale) {
        "https://fuyu.ing/community/"
    } else {
        "https://fuyu.ing/en/community/"
    }
}

pub fn github_profile_url(login: &str) -> String {
    let mut encoded = String::with_capacity(login.len());
    for byte in login.as_bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            encoded.push(*byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("https://github.com/{encoded}")
}

pub fn feedback_breakdown(dataset: &ContributorsDataset) -> FeedbackBreakdown {
    let community_issues = dataset.stats.total_issues;
    let group_feedback: u64 = dataset.group_members.iter().map(|m| m.feedback).sum();
    FeedbackBreakdown {
        community_issues,
        group_feedback,
        total: community_issues.saturating_add(group_feedback),
    }
}

pub fn hash_name(value: &str) -> u32 {
    let mut hash: u32 = 0;
    for unit in value.encode_utf16() {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(unit));
    }
    hash
}

pub fn avatar_palette_index(name: &str) -> usize {
    (hash_name(name) as usize) % AVATAR_PALETTE_COUNT
}

pub fn name_initials(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "?".to_owned();
    }
    let latin: String = trimmed.chars().filter(|ch| ch.is_ascii_alphanumeric()).collect();
    if !latin.is_empty() {
        let caps: Vec<char> = trimmed.chars().filter(|ch| ch.is_ascii_uppercase()).collect();
        if caps.len() >= 2 {
            return format!("{}{}", caps[0], caps[1]);
        }
        return latin.chars().take(2).map(|ch| ch.to_ascii_uppercase()).collect();
    }
    trimmed.chars().take(2).collect()
}

pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn is_safe_avatar(raw: &str) -> bool {
    let Some((stem, ext)) = raw.rsplit_once('.') else {
        return false;
    };
    if !matches!(ext, "png" | "jpg" | "jpeg" | "webp") || stem.is_empty() {
        return false;
    }
    if raw.contains("..") {
        return false;
    }
    stem.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn as_trimmed(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).map(str::trim).unwrap_or("").to_owned()
}

fn as_non_negative_u64(value: Option<&Value>) -> u64 {
    let Some(value) = value else {
        return 0;
    };
    if let Some(n) = value.as_u64() {
        return n;
    }
    if let Some(f) = value.as_f64()
        && f.is_finite()
        && f >= 0.0
    {
        return f.floor() as u64;
    }
    0
}

fn normalize_localized(value: Option<&Value>) -> Option<Localized> {
    let map = value?.as_object()?;
    let zh = as_trimmed(map.get("zh-CN"));
    let en = as_trimmed(map.get("en"));
    if zh.is_empty() && en.is_empty() {
        return None;
    }
    Some(Localized {
        zh: if zh.is_empty() { en.clone() } else { zh },
        en: if en.is_empty() {
            as_trimmed(map.get("zh-CN"))
        } else {
            en
        },
    })
}

fn normalize_avatar(value: Option<&Value>) -> Option<String> {
    let raw = as_trimmed(value);
    (!raw.is_empty() && is_safe_avatar(&raw)).then_some(raw)
}

fn normalize_types(value: Option<&Value>, fallback: ContributionType) -> Vec<ContributionType> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return vec![fallback];
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(kind) = item.as_str().and_then(ContributionType::parse)
            && !out.contains(&kind)
        {
            out.push(kind);
        }
    }
    if out.is_empty() {
        out.push(fallback);
    }
    out
}

pub fn normalize_contributors_dataset(raw: &Value) -> ContributorsDataset {
    let Some(obj) = raw.as_object() else {
        return ContributorsDataset::default();
    };
    let mut code_seen = BTreeSet::new();
    let mut code_contributors = Vec::new();
    if let Some(items) = obj.get("codeContributors").and_then(Value::as_array) {
        for item in items {
            let Some(map) = item.as_object() else {
                continue;
            };
            let login = as_trimmed(map.get("login"));
            if login.is_empty() {
                continue;
            }
            let key = login.to_lowercase();
            if !code_seen.insert(key) {
                continue;
            }
            let id = {
                let raw_id = as_trimmed(map.get("id"));
                if raw_id.is_empty() { login.clone() } else { raw_id }
            };
            let tier = ContributorTier::parse(&as_trimmed(map.get("tier")));
            code_contributors.push(CodeContributor {
                id,
                login,
                tier,
                commits: as_non_negative_u64(map.get("commits")),
                issues: as_non_negative_u64(map.get("issues")),
                first_date: as_trimmed(map.get("firstDate")),
                avatar: normalize_avatar(map.get("avatar")),
                role: normalize_localized(map.get("role")),
                summary: normalize_localized(map.get("summary")),
                types: normalize_types(map.get("types"), ContributionType::Code),
            });
        }
    }

    let mut reporter_seen = BTreeSet::new();
    let mut reporters = Vec::new();
    if let Some(items) = obj.get("reporters").and_then(Value::as_array) {
        for item in items {
            let Some(map) = item.as_object() else {
                continue;
            };
            let login = as_trimmed(map.get("login"));
            if login.is_empty() {
                continue;
            }
            let key = login.to_lowercase();
            if code_seen.contains(&key) || !reporter_seen.insert(key) {
                continue;
            }
            let id = {
                let raw_id = as_trimmed(map.get("id"));
                if raw_id.is_empty() { login.clone() } else { raw_id }
            };
            reporters.push(IssueReporter {
                id,
                login,
                issues: as_non_negative_u64(map.get("issues")).max(1),
                first_date: as_trimmed(map.get("firstDate")),
                avatar: normalize_avatar(map.get("avatar")),
                summary: normalize_localized(map.get("summary")),
                types: normalize_types(map.get("types"), ContributionType::Feedback),
            });
        }
    }

    let mut group_seen = BTreeSet::new();
    let mut group_members = Vec::new();
    if let Some(items) = obj.get("groupMembers").and_then(Value::as_array) {
        for item in items {
            let Some(map) = item.as_object() else {
                continue;
            };
            let id = as_trimmed(map.get("id"));
            let name = as_trimmed(map.get("name"));
            if id.is_empty() || name.is_empty() || !group_seen.insert(id.clone()) {
                continue;
            }
            group_members.push(GroupMember {
                id,
                name,
                feedback: as_non_negative_u64(map.get("feedback")).max(1),
                first_date: as_trimmed(map.get("firstDate")),
                avatar: normalize_avatar(map.get("avatar")),
            });
        }
    }

    let mut bots = Vec::new();
    if let Some(items) = obj.get("bots").and_then(Value::as_array) {
        for item in items {
            let Some(map) = item.as_object() else {
                continue;
            };
            let id = as_trimmed(map.get("id"));
            let name = as_trimmed(map.get("name"));
            let Some(role) = normalize_localized(map.get("role")) else {
                continue;
            };
            let Some(desc) = normalize_localized(map.get("desc")) else {
                continue;
            };
            let Some(url) = parse_https_url(&as_trimmed(map.get("url"))) else {
                continue;
            };
            if id.is_empty() || name.is_empty() {
                continue;
            }
            bots.push(ContributorBot { id, name, role, desc, url });
        }
    }

    let fallback_commits: u64 = code_contributors.iter().map(|p| p.commits).sum();
    let fallback_issues: u64 = code_contributors.iter().map(|p| p.issues).sum::<u64>()
        + reporters.iter().map(|r| r.issues).sum::<u64>();
    let stats = match obj.get("stats").and_then(Value::as_object) {
        Some(map) => {
            let total_commits = as_non_negative_u64(map.get("totalCommits"));
            let total_issues = as_non_negative_u64(map.get("totalIssues"));
            ContributorsStats {
                stars: as_non_negative_u64(map.get("stars")),
                forks: as_non_negative_u64(map.get("forks")),
                official_plugins: as_non_negative_u64(map.get("officialPlugins")),
                total_commits: if total_commits == 0 { fallback_commits } else { total_commits },
                total_issues: if total_issues == 0 { fallback_issues } else { total_issues },
            }
        }
        None => ContributorsStats {
            total_commits: fallback_commits,
            total_issues: fallback_issues,
            ..ContributorsStats::default()
        },
    };

    ContributorsDataset {
        generated_at: as_trimmed(obj.get("generatedAt")),
        stats,
        code_contributors,
        reporters,
        group_members,
        bots,
        community: normalize_localized(obj.get("community")).unwrap_or_default(),
    }
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.to_lowercase().contains(needle)
}

fn matches_localized(loc: Option<&Localized>, needle: &str) -> bool {
    let Some(loc) = loc else {
        return false;
    };
    contains_ci(&loc.zh, needle) || contains_ci(&loc.en, needle)
}

fn matches_code(person: &CodeContributor, filter: FilterKind, needle: &str) -> bool {
    if let Some(kind) = filter.contribution_type()
        && !person.types.contains(&kind)
    {
        return false;
    }
    if needle.is_empty() {
        return true;
    }
    contains_ci(&person.login, needle)
        || matches_localized(person.role.as_ref(), needle)
        || matches_localized(person.summary.as_ref(), needle)
}

fn matches_reporter(reporter: &IssueReporter, filter: FilterKind, needle: &str) -> bool {
    if let Some(kind) = filter.contribution_type()
        && !reporter.types.contains(&kind)
    {
        return false;
    }
    if needle.is_empty() {
        return true;
    }
    contains_ci(&reporter.login, needle) || matches_localized(reporter.summary.as_ref(), needle)
}

fn matches_group(member: &GroupMember, filter: FilterKind, needle: &str) -> bool {
    if !matches!(filter, FilterKind::All | FilterKind::Feedback) {
        return false;
    }
    needle.is_empty() || contains_ci(&member.name, needle)
}

fn matches_bot(bot: &ContributorBot, filter: FilterKind, needle: &str) -> bool {
    if !matches!(filter, FilterKind::All | FilterKind::Code) {
        return false;
    }
    if needle.is_empty() {
        return true;
    }
    contains_ci(&bot.name, needle)
        || matches_localized(Some(&bot.role), needle)
        || matches_localized(Some(&bot.desc), needle)
}

pub fn filter_contributors(
    dataset: &ContributorsDataset,
    filter: FilterKind,
    query: &str,
) -> FilteredContributors {
    let needle = query.trim().to_lowercase();
    let mut origin = Vec::new();
    let mut code = Vec::new();
    for (idx, person) in dataset.code_contributors.iter().enumerate() {
        if !matches_code(person, filter, &needle) {
            continue;
        }
        if matches!(person.tier, ContributorTier::Origin | ContributorTier::Maintainer) {
            origin.push(EntryRef::Code(idx));
        } else {
            code.push(EntryRef::Code(idx));
        }
    }
    let mut reporters = Vec::new();
    for (idx, reporter) in dataset.reporters.iter().enumerate() {
        if matches_reporter(reporter, filter, &needle) {
            reporters.push(EntryRef::Reporter(idx));
        }
    }
    let mut groups = Vec::new();
    for (idx, member) in dataset.group_members.iter().enumerate() {
        if matches_group(member, filter, &needle) {
            groups.push(EntryRef::Group(idx));
        }
    }
    let mut bots = Vec::new();
    for (idx, bot) in dataset.bots.iter().enumerate() {
        if matches_bot(bot, filter, &needle) {
            bots.push(EntryRef::Bot(idx));
        }
    }
    build_filtered(origin, code, reporters, groups, bots)
}

pub async fn filter_contributors_paced(
    dataset: &ContributorsDataset,
    filter: FilterKind,
    query: &str,
    timer: Arc<dyn Timer>,
) -> FilteredContributors {
    let needle = query.trim().to_lowercase();
    let mut spent = 0usize;
    let mut origin = Vec::new();
    let mut code = Vec::new();
    for (idx, person) in dataset.code_contributors.iter().enumerate() {
        if matches_code(person, filter, &needle) {
            if matches!(person.tier, ContributorTier::Origin | ContributorTier::Maintainer) {
                origin.push(EntryRef::Code(idx));
            } else {
                code.push(EntryRef::Code(idx));
            }
        }
        spent += person.login.len() + 64;
        if spent >= TURN_BYTES {
            spent = 0;
            let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
        }
    }
    let mut reporters = Vec::new();
    for (idx, reporter) in dataset.reporters.iter().enumerate() {
        if matches_reporter(reporter, filter, &needle) {
            reporters.push(EntryRef::Reporter(idx));
        }
        spent += reporter.login.len() + 48;
        if spent >= TURN_BYTES {
            spent = 0;
            let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
        }
    }
    let mut groups = Vec::new();
    for (idx, member) in dataset.group_members.iter().enumerate() {
        if matches_group(member, filter, &needle) {
            groups.push(EntryRef::Group(idx));
        }
        spent += member.name.len() + 48;
        if spent >= TURN_BYTES {
            spent = 0;
            let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
        }
    }
    let mut bots = Vec::new();
    for (idx, bot) in dataset.bots.iter().enumerate() {
        if matches_bot(bot, filter, &needle) {
            bots.push(EntryRef::Bot(idx));
        }
    }
    build_filtered(origin, code, reporters, groups, bots)
}

fn build_filtered(
    origin: Vec<EntryRef>,
    code: Vec<EntryRef>,
    reporters: Vec<EntryRef>,
    groups: Vec<EntryRef>,
    bots: Vec<EntryRef>,
) -> FilteredContributors {
    let origin_count = u32::try_from(origin.len()).unwrap_or(u32::MAX);
    let code_count = u32::try_from(code.len()).unwrap_or(u32::MAX);
    let reporter_count = u32::try_from(reporters.len()).unwrap_or(u32::MAX);
    let group_count = u32::try_from(groups.len()).unwrap_or(u32::MAX);
    let bot_count = u32::try_from(bots.len()).unwrap_or(u32::MAX);
    let mut entries = Vec::with_capacity(origin.len() + code.len() + reporters.len() + groups.len() + bots.len());
    entries.extend(origin);
    entries.extend(code);
    entries.extend(reporters);
    entries.extend(groups);
    entries.extend(bots);
    FilteredContributors {
        origin_count,
        code_count,
        reporter_count,
        group_count,
        bot_count,
        entries,
    }
}
