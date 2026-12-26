use std::collections::BTreeMap;

use fuyu_plugin::fake::LOCALES;
use fuyu_system_base::timer::{Due, TimerV1};
use serde_json::{Value, json};

use mail::address::account_key;
use mail::backend::{BackendBodyReply, BackendFailure};
use mail::imap::AttachmentMeta;
use mail::{AccountStatus, HEALTH_BANNER, NEW_BANNER, UNREAD_TRAIL};

use super::rig::{
    RigBuilder, health_banner_surface, make_sync_reply, new_banner_surface, onboarding_surface,
    page_surface, settings_surface, trail_surface,
};

#[test]
fn https_proxy_refused_health_alerts_offline_exemption_and_banner_withdrawal() {
    let builder = RigBuilder::new()
        .locale("en")
        .state(json!({
            "imported": true,
            "activeEmail": "net@example.com",
            "accounts": [
                { "email": "net@example.com", "imapHost": "imap.example.com", "enabled": true }
            ]
        }));
    builder.put_account_secret("net@example.com", "sec-net");
    builder
        .net
        .go_through(Some("https://secure-proxy.local:8443".into()));

    let mut rig = builder.build();
    let page = page_surface();
    assert!(
        rig.fake
            .texts(&page)
            .join(" ")
            .contains("encrypted HTTPS proxy")
    );
    assert!(rig.server.sync_requests().is_empty());

    rig.net.go_through(None);
    let timer_id = format!("sync:{}", account_key("net@example.com"));

    rig.server.set_sync(
        "net@example.com",
        Err(BackendFailure::Raw {
            step: "TCP CONNECT".into(),
            message: "network is unreachable".into(),
            via_proxy: false,
        }),
    );
    for seq in 1..=10 {
        rig.fake.pass(5 * 60_000);
        rig.fake.emit(
            TimerV1::due(),
            &Due {
                id: timer_id.clone(),
                seq,
                due_ms: 0,
                fired_ms: 0,
                missed: false,
            },
        );
    }
    assert!(rig.fake.banner(HEALTH_BANNER).is_none());

    let builder2 = RigBuilder::new()
        .locale("en")
        .state(json!({
            "imported": true,
            "activeEmail": "flaky@example.com",
            "accounts": [
                { "email": "flaky@example.com", "imapHost": "imap.example.com", "enabled": true }
            ]
        }));
    builder2.put_account_secret("flaky@example.com", "sec-flaky");
    builder2.server.set_sync(
        "flaky@example.com",
        Err(BackendFailure::Raw {
            step: "IMAP EXAMINE".into(),
            message: "connection timed out".into(),
            via_proxy: false,
        }),
    );
    let mut rig2 = builder2.build();
    let timer_flaky = format!("sync:{}", account_key("flaky@example.com"));
    assert_eq!(rig2.timer.set_for(&timer_flaky), Some(5_000));
    assert!(rig2.fake.banner(HEALTH_BANNER).is_none());

    for seq in 1..=6 {
        rig2.fake.pass(4 * 60_000);
        rig2.fake.emit(
            TimerV1::due(),
            &Due {
                id: timer_flaky.clone(),
                seq,
                due_ms: 0,
                fired_ms: 0,
                missed: false,
            },
        );
    }
    assert!(rig2.fake.banner(HEALTH_BANNER).is_none());

    rig2.fake.pass(10 * 60_000);
    rig2.fake.emit(
        TimerV1::due(),
        &Due {
            id: timer_flaky.clone(),
            seq: 7,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert!(rig2.fake.banner(HEALTH_BANNER).is_some());
    rig2.fake.audit(&health_banner_surface());

    rig2.fake.click(&settings_surface(), "Pause receiving");
    assert!(rig2.fake.banner(HEALTH_BANNER).is_none());

    let auth_builder = RigBuilder::new()
        .locale("en")
        .state(json!({
            "imported": true,
            "activeEmail": "expired@example.com",
            "accounts": [
                { "email": "expired@example.com", "imapHost": "imap.example.com", "enabled": true }
            ]
        }));
    let mut auth_rig = auth_builder.build();
    assert_eq!(
        auth_rig
            .fake
            .plugin()
            .effective_status(&auth_rig.fake.plugin().accounts[0]),
        AccountStatus::AuthRequired
    );
    assert!(auth_rig.fake.banner(HEALTH_BANNER).is_some());
    auth_rig.fake.audit(&health_banner_surface());
    auth_rig.fake.audit(&page_surface());
}

#[test]
fn legacy_migration_incomplete_retry_and_missing_secret_fallback() {
    let inc_builder = RigBuilder::new().locale("en");
    inc_builder.legacy.set_incomplete(true);
    inc_builder.legacy.put(
        "fuyu-qq-mail-settings",
        r#"{"accounts":[{"email":"old1@qq.com","enabled":true}]}"#,
    );
    let inc_rig = inc_builder.build();
    assert!(!inc_rig.fake.plugin().imported);

    let ok_builder = RigBuilder::new().locale("en");
    ok_builder.legacy.put(
        "fuyu-qq-mail-settings",
        r#"{"accounts":[
            {"email":"WithSecret@QQ.com","enabled":true},
            {"email":"withsecret@qq.com","enabled":true},
            {"email":"nosecret@163.com","imapHost":"imap.163.com:993","enabled":true}
        ]}"#,
    );
    ok_builder.legacy.put("fuyu-qq-mail-remote-images", "1");
    ok_builder
        .legacy
        .put("fuyu-settings", r#"{"mailEnabled":true}"#);
    ok_builder.put_account_secret("withsecret@qq.com", "migrated-code");
    ok_builder.server.set_sync(
        "withsecret@qq.com",
        Ok(make_sync_reply(
            1,
            0,
            vec![(1, true, "Old <old@qq.com>", "Migrated")],
        )),
    );

    let ok_rig = ok_builder.build();
    assert!(ok_rig.fake.plugin().imported);
    assert_eq!(ok_rig.fake.plugin().accounts.len(), 2);
    assert_eq!(ok_rig.fake.plugin().accounts[0].email, "withsecret@qq.com");
    assert_eq!(
        ok_rig
            .fake
            .plugin()
            .effective_status(&ok_rig.fake.plugin().accounts[0]),
        AccountStatus::Connected
    );
    assert_eq!(
        ok_rig
            .fake
            .plugin()
            .effective_status(&ok_rig.fake.plugin().accounts[1]),
        AccountStatus::AuthRequired
    );
    assert_eq!(
        ok_rig.legacy.carried().get("remoteImages"),
        Some(&Value::Bool(true))
    );
}

#[test]
fn big_data_4mb_text_5mb_and_30mb_attachments_500kb_paced_html_and_5000_uids() {
    let builder = RigBuilder::new()
        .locale("en")
        .state(json!({
            "imported": true,
            "activeEmail": "big@example.com",
            "accounts": [
                { "email": "big@example.com", "imapHost": "imap.example.com", "enabled": true }
            ]
        }));
    builder.put_account_secret("big@example.com", "sec-big");

    let mut sync_entries = Vec::new();
    for uid in 1..=25u32 {
        sync_entries.push((uid, false, "Bulk <bulk@example.com>", "Item"));
    }
    sync_entries.push((5_001, false, "Live <live@example.com>", "Arrived Mid Mark"));
    let mut initial_reply = make_sync_reply(50, 5_001, sync_entries);
    initial_reply.all_uids = (1..=5_001).collect();
    builder.server.set_sync("big@example.com", Ok(initial_reply));

    let four_mb_blob = builder.put_blob(vec![b'A'; 4 * 1024 * 1024]);
    builder.server.set_body(
        "big@example.com",
        25,
        Ok(BackendBodyReply {
            bodystructure: None,
            body_blob_id: Some(four_mb_blob),
            is_html: false,
            charset: String::new(),
            transfer_encoding: "7bit".into(),
            fragments: Vec::new(),
            inline_specs: Vec::new(),
            inline_blobs: Vec::new(),
            attachments: Vec::new(),
        }),
    );

    let mut large_html = String::with_capacity(500 * 1024);
    while large_html.len() < 490 * 1024 {
        large_html.push_str("<p>Paragraph of safe structured HTML text for pacing verification.</p>\n");
    }
    let paced_html_blob = builder.put_blob(large_html.into_bytes());
    let five_mb_att_blob = builder.put_blob(vec![0x42u8; 5 * 1024 * 1024]);
    let thirty_mb_att_blob = builder.put_blob(vec![0x24u8; 30 * 1024 * 1024]);
    builder
        .server
        .set_attachment("big@example.com", 24, "2", Ok(five_mb_att_blob));
    builder
        .server
        .set_attachment("big@example.com", 24, "3", Ok(thirty_mb_att_blob));

    builder.server.set_body(
        "big@example.com",
        24,
        Ok(BackendBodyReply {
            bodystructure: None,
            body_blob_id: Some(paced_html_blob),
            is_html: true,
            charset: String::new(),
            transfer_encoding: "7bit".into(),
            fragments: Vec::new(),
            inline_specs: Vec::new(),
            inline_blobs: Vec::new(),
            attachments: vec![
                AttachmentMeta {
                    part: "2".into(),
                    name: "archive-5mb.zip".into(),
                    mime_type: "application/zip".into(),
                    encoding: "base64".into(),
                    size_bytes: 5 * 1024 * 1024,
                },
                AttachmentMeta {
                    part: "3".into(),
                    name: "huge-30mb.bin".into(),
                    mime_type: "application/octet-stream".into(),
                    encoding: "base64".into(),
                    size_bytes: 20 * 1024 * 1024,
                },
            ],
        }),
    );

    builder
        .server
        .set_unseen_uids("big@example.com", (1..=5_000).collect());

    let mut rig = builder.build();
    let page = page_surface();
    assert_eq!(
        rig.fake
            .plugin()
            .runtime_of("big@example.com")
            .unwrap()
            .items
            .len(),
        20
    );

    rig.fake.tap(&page, "50:25");
    assert!(
        rig.fake
            .texts(&page)
            .join(" ")
            .contains("over 512 KB")
    );
    rig.fake.audit(&page);
    rig.fake.click(&page, "Back");

    let waits_before = rig.timer.waits().len();
    rig.fake.tap(&page, "50:24");
    assert!(rig.timer.waits().len() > waits_before);
    rig.fake.audit(&page);

    rig.fake.act(
        &page,
        fuyu_plugin::api::UserAct {
            action: fuyu_plugin::view::Action::of(&mail::Act::SaveAttachment("2".into())),
            ..fuyu_plugin::api::UserAct::default()
        },
    );
    assert_eq!(rig.blob.saved().len(), 1);
    assert_eq!(
        rig.blob.saved()[0].path,
        "C:/Users/test/Downloads/archive-5mb.zip"
    );

    rig.fake.act(
        &page,
        fuyu_plugin::api::UserAct {
            action: fuyu_plugin::view::Action::of(&mail::Act::SaveAttachment("3".into())),
            ..fuyu_plugin::api::UserAct::default()
        },
    );
    assert_eq!(rig.blob.saved().len(), 1);
    assert!(
        rig.fake
            .texts(&page)
            .join(" ")
            .contains("over 25 MB")
    );

    rig.fake.click(&page, "Back");
    let waits_before_mark = rig.timer.waits().len();
    rig.fake.pick(&page, "More actions", "Mark all as read");
    assert!(rig.timer.waits().len() > waits_before_mark);
    let batches = rig.server.marked_batches();
    assert_eq!(batches.len(), 10);
    assert!(batches.iter().all(|(_, b)| b.len() == 500));
    let rt = rig.fake.plugin().runtime_of("big@example.com").unwrap();
    assert!(rt.items.iter().find(|m| m.uid == 5_001).unwrap().unread);
    assert!(!rt.items.iter().find(|m| m.uid == 25).unwrap().unread);
    assert_eq!(rt.unread_count, Some(1));
}

#[test]
fn audit_all_surfaces_and_states_in_both_locales() {
    for locale in LOCALES {
        let mut empty_rig = RigBuilder::new().locale(locale).build();
        empty_rig.fake.audit(&page_surface());
        empty_rig.fake.audit(&settings_surface());
        empty_rig.fake.audit(&onboarding_surface());

        empty_rig
            .fake
            .change_settings(BTreeMap::from([("mailEnabled".into(), Value::Bool(false))]));
        empty_rig.fake.audit(&page_surface());

        let builder = RigBuilder::new()
            .locale(locale)
            .setting("showInBar", true)
            .state(json!({
                "imported": true,
                "activeEmail": "work@example.com",
                "accounts": [
                    { "email": "work@example.com", "imapHost": "imap.example.com", "enabled": true, "uidValidity": 1, "highWater": 1 },
                    { "email": "team@example.com", "imapHost": "imap.example.com", "enabled": true, "uidValidity": 2, "highWater": 1 }
                ]
            }));
        builder.put_account_secret("work@example.com", "sec-1");
        builder.put_account_secret("team@example.com", "sec-2");
        builder.server.set_sync(
            "work@example.com",
            Ok(make_sync_reply(
                1,
                1,
                vec![(1, false, "", "")],
            )),
        );
        builder.server.set_sync(
            "team@example.com",
            Err(BackendFailure::Raw {
                step: "IMAP LOGIN".into(),
                message: "A1 NO [AUTHENTICATIONFAILED] Bad code".into(),
                via_proxy: false,
            }),
        );
        let body_id = builder.put_blob(
            br#"<p>Hello <a href="https://example.com">Link</a></p><img src="https://example.com/p.png"><table><tr><th>ColA</th><th>ColB</th></tr><tr><td>1</td><td>2</td></tr></table>"#
                .to_vec(),
        );
        builder.server.set_body(
            "work@example.com",
            1,
            Ok(BackendBodyReply {
                bodystructure: None,
                body_blob_id: Some(body_id),
                is_html: true,
                charset: String::new(),
                transfer_encoding: "7bit".into(),
                fragments: Vec::new(),
                inline_specs: Vec::new(),
                inline_blobs: Vec::new(),
                attachments: vec![AttachmentMeta {
                    part: "2".into(),
                    name: "notes.txt".into(),
                    mime_type: "text/plain".into(),
                    encoding: "7bit".into(),
                    size_bytes: 120,
                }],
            }),
        );

        let mut rig = builder.build();
        let page = page_surface();
        rig.fake.audit(&page);
        rig.fake.audit(&settings_surface());
        rig.fake.audit(&onboarding_surface());
        assert!(rig.fake.trail(UNREAD_TRAIL).is_some());
        rig.fake.audit(&trail_surface());
        assert!(rig.fake.banner(HEALTH_BANNER).is_some());
        rig.fake.audit(&health_banner_surface());

        let err_texts = rig.fake.texts(&settings_surface()).join(" ");
        assert!(!err_texts.contains("  "));

        rig.fake.tap(&page, "1:1");
        rig.fake.audit(&page);

        rig.fake.command("compose");
        rig.fake.audit(&page);

        let timer_w = format!("sync:{}", account_key("work@example.com"));
        rig.server.push_sync(
            "work@example.com",
            Ok(make_sync_reply(
                1,
                2,
                vec![
                    (2, false, "Alert <alert@example.com>", "Security code 112233"),
                    (1, false, "", ""),
                ],
            )),
        );
        rig.fake.emit(
            TimerV1::due(),
            &Due {
                id: timer_w,
                seq: 1,
                due_ms: 0,
                fired_ms: 0,
                missed: false,
            },
        );
        assert!(rig.fake.banner(NEW_BANNER).is_some());
        rig.fake.audit(&new_banner_surface());
    }
}
