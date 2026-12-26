mod support;

use serde_json::json;

use crate::support::{NOW_MS, World, claude_line, choose_select, main_page, switch_tab};

const SAMPLE_OLD_HISTORY: &str = include_str!("samples/old-history.json");

#[test]
fn imports_legacy_budgets_dirs_prices_and_history_without_double_counting_or_mutating_old_files() {
    let mut world = World::new();
    let old_home = "C:/Users/demo/.fuyu";
    world.legacy.set_home(old_home);
    world.legacy.put(
        "fuyu-settings",
        &json!({
            "agentCostBudgetDaily": 12.5,
            "agentCostBudgetWeekly": 250000,
            "agentHiddenProviders": ["codex"]
        })
        .to_string(),
    );

    let custom_claude = "D:/CustomClaude";
    world.put_file(
        &format!("{old_home}/agent-config-dirs.json"),
        format!(
            "\u{feff}{}",
            json!({
                "version": 1,
                "overrides": {
                    "claudeCode": custom_claude,
                    "codex": "D:\\CustomCodex"
                }
            })
        ),
        NOW_MS - 50_000,
    );
    world.put_file(
        &format!("{old_home}/agent-token-history.json"),
        format!("\u{feff}{SAMPLE_OLD_HISTORY}"),
        NOW_MS - 40_000,
    );
    world.put_file(
        &format!("{old_home}/agent-prices.json"),
        json!({
            "claude-custom-legacy": {
                "input_cost_per_token": 0.01,
                "output_cost_per_token": 0.02
            }
        })
        .to_string(),
        NOW_MS - 30_000,
    );

    let present_old_log = "D:/CustomClaude/projects/app/present.jsonl";
    world.put_file(
        present_old_log,
        format!(
            "{}\n",
            claude_line(
                "2027-01-13T04:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/app",
                [5000, 1000, 0, 0],
                "old_present"
            )
        ),
        NOW_MS - 20_000,
    );
    world.put_file(
        &format!("{custom_claude}/projects/custom/session.jsonl"),
        format!(
            "{}\n",
            claude_line(
                "2027-01-15T03:00:00Z",
                "claude-custom-legacy",
                "E:/work/custom",
                [1000, 500, 0, 0],
                "custom_today"
            )
        ),
        NOW_MS - 10_000,
    );

    let mut fake = world.start(NOW_MS);
    assert!(world.fs.mutations().is_empty());

    let carried = world.legacy.carried();
    assert_eq!(carried.get("dailyBudget"), Some(&json!(12.5)));
    assert_eq!(carried.get("weeklyBudget"), Some(&json!(100_000)));
    assert_eq!(carried.get("codex"), Some(&json!(false)));
    assert_eq!(carried.get("claudeDir"), Some(&json!("D:/CustomClaude")));
    assert_eq!(carried.get("codexDir"), Some(&json!("D:/CustomCodex")));

    assert!(fake.wants_afresh());
    assert_eq!(world.db.meta_value("imported").as_deref(), Some("1"));

    let banner = fake.banner("budget").expect("migrated daily budget triggered");
    assert!(banner.title.contains("$20.00") && banner.title.contains("$12.50"), "{}", banner.title);

    let spend_texts = fake.texts(&main_page()).join(" | ");
    assert!(spend_texts.contains("$20.00"), "{spend_texts}");

    switch_tab(&mut fake, &main_page(), "tokens");
    choose_select(&mut fake, &main_page(), "占比时间范围", "1M");
    let token_texts = fake.texts(&main_page()).join(" | ");
    assert!(token_texts.contains("1.5K"), "{token_texts}");
    assert!(token_texts.contains("12.5K"), "{token_texts}");
    assert!(!token_texts.contains("18.5K"), "{token_texts}");
    assert!(!token_texts.contains("9.3K"), "{token_texts}");

    let saved_state = fake.stop();
    world.saved_state = Some(saved_state);
    let fake_restarted = world.start(NOW_MS + 60_000);
    assert!(!fake_restarted.wants_afresh());
}

#[test]
fn incomplete_legacy_settings_wait_for_next_start_and_respect_user_choices() {
    let world = World::new();
    let old_home = "C:/Users/demo/.fuyu";
    world.legacy.set_home(old_home);
    world.legacy.put(
        "fuyu-settings",
        &json!({
            "agentCostBudgetDaily": 25,
            "agentCostBudgetWeekly": 80
        })
        .to_string(),
    );
    world.legacy.choose("dailyBudget");
    world.legacy.set_incomplete(true);

    let mut first = world.start(NOW_MS);
    assert_eq!(world.db.meta_value("imported"), None);
    assert!(world.legacy.carried().is_empty());
    let _ = first.stop();

    world.legacy.set_incomplete(false);
    let mut second = world.start(NOW_MS + 10_000);
    assert_eq!(world.db.meta_value("imported").as_deref(), Some("1"));
    let carried = world.legacy.carried();
    assert!(!carried.contains_key("dailyBudget"));
    assert_eq!(carried.get("weeklyBudget"), Some(&json!(80)));
    let _ = second.stop();
}

#[test]
fn corrupt_or_unknown_version_legacy_files_fall_back_cleanly() {
    let world = World::new();
    let old_home = "C:/Users/demo/.fuyu";
    world.legacy.set_home(old_home);
    world.legacy.put("fuyu-settings", "{broken json");
    world.put_file(
        &format!("{old_home}/agent-token-history.json"),
        json!({ "version": 99, "frozen": { "2027-01-10": {} } }).to_string(),
        NOW_MS - 10_000,
    );
    world.put_file(
        &format!("{old_home}/agent-prices.json"),
        "not json at all",
        NOW_MS - 10_000,
    );

    let mut fake = world.start(NOW_MS);
    assert_eq!(world.db.meta_value("imported").as_deref(), Some("1"));
    assert_eq!(world.db.frozen_count(), 0);
    let texts = fake.texts(&main_page()).join(" | ");
    assert!(texts.contains("还没有花费或 Token 记录"), "{texts}");
}
