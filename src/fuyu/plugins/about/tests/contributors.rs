use std::sync::Arc;

use about::contributors::{
    AVATAR_PALETTE_COUNT, ContributionType, ContributorTier, FilterKind, ISSUES_NEW_URL,
    PROJECT_REPO_URL, avatar_palette_index, bundled_dataset, feedback_breakdown,
    github_profile_url, name_initials, normalize_contributors_dataset, website_community_url,
};
use about::page::{CONTRIBUTORS_LIST, SEARCH_INPUT};
use about::{About, Act, CONTRIBUTORS_PAGE, Notice};
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{Fake, LOCALES};
use fuyu_plugin::view::Action;
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");

fn contributors_surface() -> Surface {
    Surface::new(Point::Settings, CONTRIBUTORS_PAGE)
}

fn english_dataset_json() -> String {
    json!({
        "version": 1,
        "generatedAt": "2026-12-23",
        "stats": {
            "stars": 613,
            "forks": 13,
            "officialPlugins": 28,
            "totalCommits": 10278,
            "totalIssues": 120
        },
        "codeContributors": [
            {
                "id": "flyl1u",
                "login": "flyl1u",
                "tier": "origin",
                "commits": 142,
                "issues": 0,
                "firstDate": "2026-07-04",
                "avatar": "gh-flyl1u.png",
                "role": { "zh-CN": "起源", "en": "Origin" },
                "summary": { "zh-CN": "原项目作者", "en": "Creator of the original project." },
                "types": ["code", "design"]
            },
            {
                "id": "TixXin",
                "login": "TixXin",
                "tier": "maintainer",
                "commits": 9868,
                "issues": 0,
                "firstDate": "2026-11-03",
                "avatar": "gh-TixXin.png",
                "role": { "zh-CN": "主创", "en": "Creator & Maintainer" },
                "summary": { "zh-CN": "浮屿维护者", "en": "Creator and maintainer." },
                "types": ["code", "design", "docs", "plugin", "test", "i18n"]
            },
            {
                "id": "ShengLin1001",
                "login": "ShengLin1001",
                "tier": "core",
                "commits": 237,
                "issues": 79,
                "firstDate": "2026-11-06",
                "avatar": "gh-ShengLin1001.png",
                "role": { "zh-CN": "核心协作者", "en": "Core Collaborator" },
                "types": ["code", "feedback"]
            }
        ],
        "reporters": [
            { "id": "QinqianFR", "login": "QinqianFR", "issues": 11, "firstDate": "2026-12-09", "types": ["feedback"] }
        ],
        "groupMembers": [
            { "id": "g-1", "name": "Lucifer", "feedback": 30, "firstDate": "2026-11-25" },
            { "id": "g-2", "name": "Cloud", "feedback": 5, "firstDate": "2026-12-07" }
        ],
        "bots": [
            {
                "id": "dependabot",
                "name": "dependabot",
                "role": { "zh-CN": "依赖看门人", "en": "Dependency Keeper" },
                "desc": { "zh-CN": "更新依赖", "en": "Keeps dependencies up to date." },
                "url": "https://github.com/dependabot"
            }
        ],
        "community": {
            "zh-CN": "谢谢群里每一位提过反馈的伙伴。",
            "en": "Thank you to everyone in the community who shared feedback."
        }
    })
    .to_string()
}

#[test]
fn bundled_dataset_loads_and_computes_feedback_breakdown() {
    let dataset = bundled_dataset();
    assert_eq!(dataset.code_contributors.len(), 8);
    assert_eq!(dataset.reporters.len(), 22);
    assert_eq!(dataset.group_members.len(), 35);
    assert_eq!(dataset.bots.len(), 2);
    assert_eq!(dataset.code_contributors[0].login, "flyl1u");
    assert_eq!(dataset.code_contributors[0].tier, ContributorTier::Origin);
    assert_eq!(dataset.code_contributors[1].login, "TixXin");
    assert_eq!(dataset.code_contributors[1].tier, ContributorTier::Maintainer);

    let breakdown = feedback_breakdown(dataset);
    assert_eq!(breakdown.community_issues, 120);
    assert_eq!(breakdown.group_feedback, 188);
    assert_eq!(breakdown.total, 308);

    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    let surface = contributors_surface();
    fake.show(&surface);
    fake.audit(&surface);
    let rows = fake.rows(&surface, CONTRIBUTORS_LIST, 0, 60);
    assert_eq!(rows.len(), 60);
    let rest = fake.rows(&surface, CONTRIBUTORS_LIST, 60, 120);
    assert_eq!(rest.len(), 7);
}

#[test]
fn normalizer_deduplicates_strips_unsafe_avatars_and_urls() {
    let empty = normalize_contributors_dataset(&json!(null));
    assert!(empty.is_empty());

    let parsed = normalize_contributors_dataset(&json!({
        "version": 1,
        "generatedAt": "2026-12-21",
        "stats": { "stars": 602, "forks": 12, "officialPlugins": 28, "totalCommits": 9427, "totalIssues": 120 },
        "codeContributors": [
            { "id": "flyl1u", "login": "flyl1u", "tier": "origin", "commits": 142, "issues": 0, "firstDate": "2026-07-04", "avatar": "gh-flyl1u.png", "types": ["code", "invalid"] },
            { "id": "dup", "login": "FLYL1U", "tier": "code", "commits": 1, "avatar": "../bad.png" },
            { "id": "TixXin", "login": "TixXin", "tier": "maintainer", "commits": 9017, "avatar": "gh-TixXin.png", "summary": { "zh-CN": "主创", "en": "Creator" }, "types": [] },
            { "login": "" }
        ],
        "reporters": [
            { "login": "flyl1u", "issues": 5 },
            { "login": "QinqianFR", "issues": 11, "firstDate": "2026-11-05", "avatar": "gh-QinqianFR.png" },
            { "login": "bad-avatar", "issues": 0, "avatar": "https://evil.example/a.png" }
        ],
        "groupMembers": [
            { "id": "g-1", "name": "Alice", "feedback": 5, "firstDate": "2026-11-02", "avatar": "wx-g-1.jpg" },
            { "id": "g-1", "name": "Dup", "feedback": 2 },
            { "id": "g-2", "name": "Bob", "feedback": 0, "avatar": "../escape.jpg" },
            { "id": "", "name": "NoId" }
        ],
        "bots": [
            { "id": "b1", "name": "Bot", "role": { "zh-CN": "助手", "en": "Bot" }, "desc": { "zh-CN": "说明", "en": "Desc" }, "url": "https://github.com/TixXin/fuyu" },
            { "id": "b2", "name": "Unsafe", "role": { "zh-CN": "坏", "en": "Bad" }, "desc": { "zh-CN": "坏", "en": "Bad" }, "url": "javascript:alert(1)" }
        ],
        "community": { "zh-CN": "感谢群友", "en": "Thanks everyone" }
    }));

    assert_eq!(parsed.code_contributors.len(), 2);
    assert_eq!(parsed.code_contributors[0].types, [ContributionType::Code]);
    assert_eq!(parsed.code_contributors[1].types, [ContributionType::Code]);
    assert_eq!(parsed.reporters.len(), 2);
    assert_eq!(parsed.reporters[1].issues, 1);
    assert!(parsed.reporters[1].avatar.is_none());
    assert_eq!(parsed.group_members.len(), 2);
    assert_eq!(parsed.group_members[1].feedback, 1);
    assert!(parsed.group_members[1].avatar.is_none());
    assert_eq!(parsed.bots.len(), 1);

    assert_eq!(name_initials("TixXin"), "TX");
    assert_eq!(name_initials("flyl1u"), "FL");
    assert_eq!(name_initials("   "), "?");
    assert!(avatar_palette_index("TixXin") < AVATAR_PALETTE_COUNT);
    assert_eq!(avatar_palette_index("TixXin"), avatar_palette_index("TixXin"));
    assert_eq!(github_profile_url("TixXin"), "https://github.com/TixXin");
}

#[test]
fn filtering_searching_and_opening_profile_and_website_links() {
    let fs = Arc::new(FakeFs::default());
    fs.put("data/test-plugin/contributors.json", english_dataset_json());
    let shell = Arc::new(FakeShellIntegration::default());

    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<FsV1>(fs)
        .serve::<ShellIntegrationV1>(shell.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    let surface = contributors_surface();
    fake.show(&surface);

    fake.act(
        &surface,
        UserAct { action: Action::of(&Act::Filter), value: Some(json!(["i18n"])), ..UserAct::default() },
    );
    assert_eq!(fake.plugin().filter, FilterKind::I18n);
    assert_eq!(fake.plugin().filtered.total(), 1);
    assert_eq!(fake.rows(&surface, CONTRIBUTORS_LIST, 0, 10)[0].id, "code:TixXin");

    fake.type_into(&surface, SEARCH_INPUT, "no-such-person");
    assert_eq!(fake.plugin().filtered.total(), 0);
    fake.click(&surface, "显示全部");
    assert_eq!(fake.plugin().filter, FilterKind::All);
    assert!(fake.plugin().query.is_empty());
    assert_eq!(fake.plugin().filtered.total(), 7);

    fake.tap(&surface, "code:flyl1u");
    fake.tap(&surface, "bot:dependabot");
    fake.click(&surface, "官网贡献者墙");
    fake.click(&surface, "参与贡献");
    fake.click(&surface, "提个反馈");

    assert_eq!(
        shell.opened(),
        [
            "https://github.com/flyl1u",
            "https://github.com/dependabot",
            website_community_url("zh-CN"),
            PROJECT_REPO_URL,
            ISSUES_NEW_URL,
        ]
    );
    assert_eq!(website_community_url("en"), "https://fuyu.ing/en/community/");
}

#[test]
fn handles_five_thousand_contributors_with_pacing_and_virtual_rows() {
    let mut reporters = Vec::with_capacity(3_000);
    for i in 0..3_000 {
        reporters.push(json!({
            "id": format!("rep-{i}"),
            "login": format!("reporter-{i:04}"),
            "issues": (i % 5) + 1,
            "firstDate": "2026-12-01",
            "types": ["feedback"]
        }));
    }
    let mut group_members = Vec::with_capacity(2_000);
    for i in 0..2_000 {
        group_members.push(json!({
            "id": format!("g-{i}"),
            "name": format!("Member {i:04}"),
            "feedback": 2,
            "firstDate": "2026-12-02"
        }));
    }
    let big_json = json!({
        "version": 1,
        "generatedAt": "2026-12-25",
        "stats": { "stars": 1000, "forks": 50, "officialPlugins": 30, "totalCommits": 12000, "totalIssues": 4000 },
        "codeContributors": [
            { "id": "TixXin", "login": "TixXin", "tier": "maintainer", "commits": 10000, "types": ["code"] }
        ],
        "reporters": reporters,
        "groupMembers": group_members,
        "bots": [],
        "community": { "zh-CN": "谢谢大家", "en": "Thank you all" }
    })
    .to_string();

    for locale in LOCALES {
        let fs = Arc::new(FakeFs::default());
        fs.put("data/test-plugin/contributors.json", big_json.as_bytes());
        let timer = Arc::new(FakeTimer::default());
        let mut fake = Fake::<About>::new()
            .manifest(CARGO)
            .locale(locale)
            .serve::<FsV1>(fs)
            .serve::<TimerV1>(timer.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();

        let surface = contributors_surface();
        fake.show(&surface);
        assert_eq!(fake.plugin().filtered.total(), 5_001);
        assert!(!timer.waits().is_empty());
        assert_eq!(fake.rows(&surface, CONTRIBUTORS_LIST, 0, 60).len(), 60);
        assert_eq!(fake.rows(&surface, CONTRIBUTORS_LIST, 4_960, 5_001).len(), 41);
        fake.audit(&surface);

        fake.type_into(&surface, SEARCH_INPUT, "reporter-2999");
        assert_eq!(fake.plugin().filtered.total(), 1);
    }
}

#[test]
fn handles_oversized_external_dataset_without_crashing() {
    let fs = Arc::new(FakeFs::default());
    let oversized = vec![b' '; 5 * 1024 * 1024];
    fs.put("data/test-plugin/contributors.json", oversized);

    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<FsV1>(fs)
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    let surface = contributors_surface();
    fake.show(&surface);
    assert_eq!(fake.plugin().notice, Some(Notice::DatasetTooLarge));
    assert_eq!(fake.plugin().active_dataset().code_contributors.len(), 8);
    assert!(fake.texts(&surface).iter().any(|t| t.contains("太大")));
    fake.audit(&surface);
}

#[test]
fn audit_contributors_in_zh_and_en_including_empty_and_filtered_states() {
    let surface = contributors_surface();
    for locale in LOCALES {
        let fs = Arc::new(FakeFs::default());
        fs.put("data/test-plugin/contributors.json", english_dataset_json());
        let shell = Arc::new(FakeShellIntegration::default());
        let mut app = Fake::<About>::new()
            .manifest(CARGO)
            .locale(locale)
            .serve::<FsV1>(fs)
            .serve::<ShellIntegrationV1>(shell.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        app.show(&surface);
        app.audit(&surface);

        app.type_into(&surface, SEARCH_INPUT, "missing-query");
        app.audit(&surface);

        let empty_fs = Arc::new(FakeFs::default());
        empty_fs.put(
            "data/test-plugin/contributors.json",
            json!({ "version": 1, "codeContributors": [], "reporters": [], "groupMembers": [], "bots": [] }).to_string(),
        );
        let mut empty_app = Fake::<About>::new()
            .manifest(CARGO)
            .locale(locale)
            .serve::<FsV1>(empty_fs)
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        empty_app.show(&surface);
        empty_app.audit(&surface);
    }
}
