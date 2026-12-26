mod support;

use agent_usage::cursor::{Stored, classify, parse_usage, plan_label};
use agent_usage::dsh::{
    config_uses_default_endpoints, parse_account_summary, parse_api_balance,
    parse_credentials_yaml, sum_decimal_strings,
};
use agent_usage::workbuddy::plan_of;
use fuyu_system_data::db::{Page, Value as DbValue};
use serde_json::json;
use support::{NOW, Stage};

const MINUTE: u64 = 60_000;

fn only(setting: &'static str) -> Stage {
    Stage::new()
        .set("claude", false)
        .set("codex", false)
        .set("antigravity", false)
        .set(setting, true)
}

#[test]
fn dsh_parsers_and_custom_endpoint_guard_work() {
    assert_eq!(sum_decimal_strings("10.10", "0.20").as_deref(), Some("10.30"));
    assert_eq!(
        sum_decimal_strings("56.8285536000000000", "0.00").as_deref(),
        Some("56.8285536000000000")
    );
    let api = r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"56.8285536000000000","granted_balance":"0.00","topped_up_balance":"56.8285536000000000"}]}"#;
    let (avail, wallets) = parse_api_balance(api).expect("api");
    assert!(avail && wallets[0].total == "56.8285536000000000");

    let account = json!({
        "code": 0,
        "data": {
            "biz_code": 0,
            "biz_data": {
                "normal_wallets": [{"currency": "CNY", "balance": "10.109"}],
                "bonus_wallets": [{"currency": "CNY", "balance": "0.209"}]
            }
        }
    });
    let (_, wallets) = parse_account_summary(&account.to_string()).expect("account");
    assert_eq!(wallets[0].total, "10.318");

    let yaml = "\u{feff}version: 1\nrecords:\n  deepseek-account-platform/default:\n    kind: grant\n    payload:\n      version: 1\n      token: tok-FAKE-1\n      issuer: https://platform.deepseek.com\nrefs:\n  DEEPSEEK_API_KEY: \"sk-FAKE-999\"\n";
    assert!(parse_credentials_yaml(yaml, false).is_some());
    assert!(parse_credentials_yaml(yaml, true).is_some());
    assert!(config_uses_default_endpoints(
        "baseURL: https://api.deepseek.com/\napiKeyEnv: DEEPSEEK_API_KEY\n"
    ));
    assert!(!config_uses_default_endpoints(
        "baseURL: https://my-proxy.example.com\n"
    ));
}

#[test]
fn dsh_shows_official_balance_even_on_third_party_model_and_blocks_custom_gateway() {
    let checkpoint = json!({
        "version": 7,
        "record": {
            "rows": {
                "sessionListMetadata": { "ver": 1, "val": { "blank": false } },
                "modelSelection": { "ver": 3, "val": { "lastUsed": { "provider": "openrouter" } } }
            }
        }
    });
    let api_balance = json!({
        "is_available": true,
        "balance_infos": [{
            "currency": "CNY",
            "total_balance": "56.8285536000000000",
            "topped_up_balance": "50.009",
            "granted_balance": "6.819"
        }]
    });
    let mut world = only("dsh")
        .file(
            "C:/home/.dsh/storages/session_projcache/sessions/s1.json",
            checkpoint.to_string(),
        )
        .file(
            "C:/home/.dsh/.credentials.yaml",
            "version: 1\nrefs:\n  DEEPSEEK_API_KEY: sk-dsh-FAKE\n",
        )
        .answer("api.deepseek.com/user/balance", 200, &api_balance.to_string())
        .start();

    assert!(
        world.shows("余额 ¥56.82") && world.shows("充值 ¥50.00 · 赠送 ¥6.81"),
        "{:?}",
        world.texts()
    );
    assert_eq!(world.urls(), ["https://api.deepseek.com/user/balance"]);

    let mut blocked = only("dsh")
        .file(
            "C:/home/.dsh/storages/session_projcache/sessions/s1.json",
            checkpoint.to_string(),
        )
        .file(
            "C:/home/.dsh/.credentials.yaml",
            "version: 1\nrefs:\n  DEEPSEEK_API_KEY: sk-dsh-FAKE\n",
        )
        .file(
            "C:/home/.dsh/cordis.patch.yml",
            "baseURL: https://custom.gateway.local\n",
        )
        .answer("api.deepseek.com/user/balance", 200, &api_balance.to_string())
        .start();
    assert!(blocked.shows("自定义网关"), "{:?}", blocked.texts());
    assert!(blocked.asked().is_empty());
}

#[test]
fn cursor_parsers_and_token_classification_work() {
    assert!(matches!(classify("aaa.bbb.ccc"), Some(Stored::Plain(_))));
    assert!(matches!(classify("\"aaa.bbb.ccc\""), Some(Stored::Plain(_))));
    assert!(matches!(
        classify("scoped:v1:user:aaa.bbb.ccc"),
        Some(Stored::Plain(_))
    ));
    assert!(matches!(
        classify("cursor-safe-storage:v1:djEwMTIzNDU2Nzg5MA=="),
        Some(Stored::Encrypted)
    ));
    assert!(classify("cursor-safe-storage:v1:not-base64!").is_none());
    assert_eq!(plan_label("\"free_trial\"").as_deref(), Some("Free Trial"));

    let answer = json!({
        "billingCycleEnd": "1800086400000",
        "planUsage": { "totalPercentUsed": 60.0, "autoPercentUsed": 12.5, "apiPercentUsed": 47.5 },
        "enabled": true
    });
    let windows = parse_usage(&answer).expect("windows");
    assert_eq!(windows.len(), 3);
    assert_eq!((windows[0].name.as_str(), windows[0].used), ("month", 60.0));
    assert_eq!(
        (windows[1].name.as_str(), windows[1].used),
        ("cursorAuto", 12.5)
    );
    assert_eq!(
        parse_usage(&json!({ "usesPooledEnterpriseAllowance": true, "usagePercent": 5 })),
        None
    );
}

#[test]
fn cursor_reads_sqlite_plain_token_shows_usage_and_enforces_manual_wait() {
    let stage = only("cursor")
        .set("bar", "always")
        .file(
            "C:/home/AppData/Roaming/Cursor/User/globalStorage/state.vscdb",
            "sqlite",
        )
        .answer(
            "GetCurrentPeriodUsage",
            200,
            &json!({
                "billingCycleEnd": NOW + 86_400_000,
                "planUsage": { "totalPercentUsed": 62.0, "autoPercentUsed": 15.0 }
            })
            .to_string(),
        );
    stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![vec![DbValue::Text("\"eyJ.cursor.FAKE\"".to_owned())]],
    });
    stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![vec![DbValue::Text("pro".to_owned())]],
    });
    let mut world = stage.start();
    assert!(
        world.shows("Cursor") && world.shows("Pro") && world.shows("62%"),
        "{:?}",
        world.texts()
    );
    assert!(world.trail().is_some());
    assert_eq!(world.asked().len(), 1);
    assert!(world.asked()[0].no_redirect);
    let report = world.fake.plugin().report();
    let told = report
        .accounts
        .iter()
        .find(|account| account.id == "cursor")
        .expect("cursor in the report");
    assert_eq!(told.usage.source, fuyu_contracts_ai::usage::Source::Cursor);

    world.stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![vec![DbValue::Text("\"eyJ.cursor.FAKE\"".to_owned())]],
    });
    world.stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![vec![DbValue::Text("pro".to_owned())]],
    });
    world.click("刷新");
    assert_eq!(world.asked().len(), 1);
    assert!(world.shows("60 秒后能再查"), "{:?}", world.texts());
}

#[test]
fn cursor_encrypted_safe_storage_explains_sandbox_limit_and_missing_db_stays_hidden() {
    let mut hidden = only("cursor").start();
    assert!(!hidden.shows("Cursor"), "{:?}", hidden.texts());

    let stage = only("cursor").file(
        "C:/home/AppData/Roaming/Cursor/User/globalStorage/state.vscdb",
        "sqlite",
    );
    stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![vec![DbValue::Text(
            "cursor-safe-storage:v1:djEwMTIzNDU2Nzg5MA==".to_owned(),
        )]],
    });
    stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![],
    });
    let mut encrypted = stage.start();
    assert!(encrypted.shows("Safe Storage"), "{:?}", encrypted.texts());
    assert!(encrypted.asked().is_empty());
}

#[test]
fn workbuddy_aggregates_local_credits_plan_and_handles_large_files() {
    assert_eq!(
        plan_of(&json!({ "type": "personal", "editionType": "experience" })).as_deref(),
        Some("free")
    );
    assert_eq!(
        plan_of(&json!({ "type": "personal", "editionType": "free", "isPro": true })).as_deref(),
        Some("pro")
    );
    assert_eq!(
        plan_of(&json!({ "type": "enterprise", "editionType": "free" })).as_deref(),
        Some("enterprise")
    );

    let rec1 = json!({
        "id": "m1",
        "sessionId": "s1",
        "timestamp": NOW - 600_000,
        "providerData": { "rawUsage": { "credit": 12.5, "total_tokens": 4000 } }
    });
    let rec2 = json!({
        "id": "m2",
        "sessionId": "s2",
        "timestamp": NOW - 2 * 86_400_000,
        "providerData": { "rawUsage": { "credit": 30.25, "total_tokens": 8500 } }
    });
    let rec3 = json!({
        "id": "m3",
        "sessionId": "s2",
        "timestamp": NOW - 10 * 86_400_000,
        "providerData": { "rawUsage": { "credit": 7.25, "total_tokens": 1500 } }
    });
    let snapshot = json!({
        "primary": {
            "uid": "u1",
            "type": "personal",
            "editionType": "pro",
            "savedAt": NOW - 60_000
        }
    });
    let mut large = format!("{rec1}\n{rec1}\n");
    let filler = "{\"filler\":\"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"}\n";
    while large.len() < 4_200_000 {
        large.push_str(filler);
    }

    let mut world = only("workbuddy")
        .file("C:/home/.workbuddy/projects/p1/s1.jsonl", large)
        .file(
            "C:/home/.workbuddy-ai/projects/p2/s2.jsonl",
            format!("{rec2}\n{rec3}\n"),
        )
        .file(
            "C:/home/.workbuddy/storage/skeleton/account-snapshot.json",
            snapshot.to_string(),
        )
        .start();

    assert!(
        world.shows("WorkBuddy")
            && world.shows("pro")
            && world.shows("近 7 天已用 42.75 积分")
            && world.shows("今天 12.50 积分 · 共 2 个会话"),
        "{:?}",
        world.texts()
    );
    assert!(world.asked().is_empty());
    world.later(MINUTE);
}
