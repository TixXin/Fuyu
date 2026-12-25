use fuyu_contracts_messages::{MessagesV1, Opened};
use fuyu_plugin::Closed;
use fuyu_plugin::view::{Node, Tab};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_input::clipboard::Data as ClipData;
use fuyu_system_machine::power::PowerV1;
use serde_json::json;

use mail::address::account_key;
use mail::backend::{BackendBodyReply, BackendFailure, BackendSyncReply};
use mail::imap::RawUidSummary;
use mail::{AccountStatus, NEW_BANNER, UNREAD_TRAIL};

use super::rig::{
    RigBuilder, make_sync_reply, new_banner_surface, onboarding_surface, page_surface,
    settings_surface, trail_surface,
};

fn find_tabs(node: &Node) -> Option<Vec<Tab>> {
    match node {
        Node::Tabs(t) => Some(t.items.clone()),
        Node::Stack(s) => s.children.iter().find_map(find_tabs),
        _ => None,
    }
}

#[test]
fn connect_up_to_five_accounts_presets_failed_first_connect_and_confirm_disconnect() {
    let mut rig = RigBuilder::new().locale("en").build();
    let settings = settings_surface();
    let onboarding = onboarding_surface();
    rig.fake.audit(&settings);
    rig.fake.audit(&onboarding);

    rig.fake.type_into(&settings, "account-email", "alice");
    rig.fake.click(&settings, "@qq.com");
    assert_eq!(rig.fake.plugin().form.email, "alice@qq.com");
    rig.fake.click(&settings, "How to get a QQ Mail authorization code");
    assert_eq!(
        rig.shell.opened(),
        vec!["https://service.mail.qq.com/detail/0/75"]
    );

    rig.server.expect_secret("bad@163.com", "right-secret");
    rig.fake.type_into(&settings, "account-email", "bad@163.com");
    rig.fake.type_into(&settings, "account-code", "wrong-secret");
    rig.fake.click(&settings, "Connect mailbox");
    assert!(rig.fake.plugin().accounts.is_empty());
    let texts = rig.fake.texts(&settings).join(" ");
    assert!(texts.contains("refused sign-in"));
    assert!(!texts.contains("wrong-secret"));

    for idx in 1..=5 {
        let email = format!("user{idx}@example.com");
        let secret = format!("top-secret-code-{idx}");
        rig.server.expect_secret(&email, &secret);
        rig.server.set_sync(
            &email,
            Ok(make_sync_reply(
                100,
                1,
                vec![(10, false, "Team <team@example.com>", "Welcome")],
            )),
        );
        rig.fake.type_into(&settings, "account-email", &email);
        rig.fake.type_into(&settings, "account-code", &secret);
        rig.fake.click(&settings, "Connect mailbox");
    }
    assert_eq!(rig.fake.plugin().accounts.len(), 5);
    rig.fake.audit(&settings);

    let saved_json = serde_json::to_string(&rig.fake.saved()).unwrap();
    for idx in 1..=5 {
        assert!(!saved_json.contains(&format!("top-secret-code-{idx}")));
    }
    assert!(!saved_json.contains("Welcome"));

    rig.secrets.set_unreadable(true);
    rig.fake.click(&settings, "Disconnect");
    assert_eq!(
        rig.fake.asking(&settings),
        vec!["Disconnect and delete the saved code?"]
    );
    assert_eq!(rig.fake.plugin().accounts.len(), 5);
    rig.fake.click(&settings, "Disconnect and delete the saved code?");
    assert_eq!(rig.fake.plugin().accounts.len(), 5);
    assert_eq!(
        rig.fake.plugin().effective_status(&rig.fake.plugin().accounts[0]),
        AccountStatus::Paused
    );
    assert!(
        rig.fake
            .texts(&settings)
            .join(" ")
            .contains("deleting the saved code from the credential store failed")
    );

    rig.secrets.set_unreadable(false);
    rig.fake.click(&settings, "Disconnect");
    rig.fake.click(&settings, "Disconnect and delete the saved code?");
    assert_eq!(rig.fake.plugin().accounts.len(), 4);
}

#[test]
fn baseline_incremental_sync_cursor_idle_vs_poll_and_tabs_without_connected_dot() {
    let builder = RigBuilder::new()
        .locale("en")
        .setting("showInBar", true)
        .state(json!({
            "imported": true,
            "activeEmail": "a@example.com",
            "accounts": [
                { "email": "a@example.com", "imapHost": "imap.example.com", "enabled": true, "uidValidity": 10, "highWater": 5 },
                { "email": "b@example.com", "imapHost": "imap.example.com", "enabled": true, "uidValidity": 20, "highWater": 1 }
            ]
        }));
    builder.put_account_secret("a@example.com", "sec-a");
    builder.put_account_secret("b@example.com", "sec-b");
    builder.server.set_sync(
        "a@example.com",
        Ok(make_sync_reply(
            10,
            2,
            vec![
                (7, false, "Alice <alice@example.com>", "Existing Unread"),
                (6, true, "Bob <bob@example.com>", "Existing Read"),
            ],
        )),
    );
    let mut b_reply = make_sync_reply(
        20,
        3,
        vec![(2, false, "Carol <carol@example.com>", "Other Box")],
    );
    b_reply.capabilities = vec!["IMAP4rev1".into()];
    builder.server.set_sync("b@example.com", Ok(b_reply));

    let mut rig = builder.build();
    let page = page_surface();
    assert!(rig.fake.banner(NEW_BANNER).is_none());

    assert_eq!(
        rig.timer.set_for(&format!("sync:{}", account_key("a@example.com"))),
        Some(60_000)
    );
    assert_eq!(
        rig.timer.set_for(&format!("sync:{}", account_key("b@example.com"))),
        Some(5_000)
    );

    let trail = rig.fake.trail(UNREAD_TRAIL).expect("unread trail");
    assert_eq!(trail.text, "5");
    rig.fake.audit(&trail_surface());

    let tree = rig.fake.render(&page);
    let tab_items = find_tabs(&tree).expect("account tabs");
    assert_eq!(tab_items.len(), 2);
    assert_eq!(tab_items[0].count, Some(2));
    assert!(!tab_items[0].dot);
    assert_eq!(tab_items[1].count, Some(3));
    assert!(!tab_items[1].dot);
    rig.fake.audit(&page);

    rig.server.push_sync(
        "a@example.com",
        Ok(BackendSyncReply {
            capabilities: vec!["IMAP4rev1".into(), "IDLE".into()],
            id_reply_lines: Vec::new(),
            uid_validity: 10,
            all_uids: vec![9, 8, 7, 6],
            unseen_count: 4,
            fetched: vec![
                RawUidSummary {
                    uid: 9,
                    seen: false,
                    internal_date_ms: Some(1_800_000_010_000),
                    raw_headers: None,
                },
                RawUidSummary {
                    uid: 7,
                    seen: false,
                    internal_date_ms: None,
                    raw_headers: None,
                },
            ],
            idle_rejected: false,
            changed_during_sync: false,
        }),
    );
    let timer_a = format!("sync:{}", account_key("a@example.com"));
    rig.fake.emit(
        TimerV1::due(),
        &Due {
            id: timer_a.clone(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert_eq!(rig.fake.plugin().accounts[0].high_water, Some(7));
    let tab_items_err = find_tabs(&rig.fake.render(&page)).unwrap();
    assert!(tab_items_err[0].dot);

    rig.server.push_sync(
        "a@example.com",
        Ok(BackendSyncReply {
            capabilities: vec!["IMAP4rev1".into(), "IDLE".into()],
            id_reply_lines: Vec::new(),
            uid_validity: 10,
            all_uids: vec![9, 8, 7, 6],
            unseen_count: 3,
            fetched: vec![
                RawUidSummary {
                    uid: 9,
                    seen: false,
                    internal_date_ms: Some(1_800_000_020_000),
                    raw_headers: Some("From: Security <sec@example.com>\r\nSubject: Your login code is 654321\r\n\r\n".into()),
                },
                RawUidSummary {
                    uid: 8,
                    seen: false,
                    internal_date_ms: Some(1_800_000_015_000),
                    raw_headers: Some("From: Team <team@example.com>\r\nSubject: Earlier Unread\r\n\r\n".into()),
                },
                RawUidSummary {
                    uid: 7,
                    seen: true,
                    internal_date_ms: None,
                    raw_headers: None,
                },
                RawUidSummary {
                    uid: 6,
                    seen: true,
                    internal_date_ms: None,
                    raw_headers: None,
                },
            ],
            idle_rejected: false,
            changed_during_sync: false,
        }),
    );
    rig.fake.emit(
        TimerV1::due(),
        &Due {
            id: timer_a.clone(),
            seq: 2,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );

    let banner = rig.fake.banner(NEW_BANNER).expect("new mail banner");
    assert_eq!(banner.title, "Security <sec@example.com>");
    assert!(banner.body.contains("(+1 more)"));
    rig.fake.audit(&new_banner_surface());

    rig.fake.click(&new_banner_surface(), "Copy code 654321");
    let clip = rig.clipboard.content();
    assert_eq!(clip.text, Some(ClipData::Inline("654321".into())));
    let read_back = fuyu_system_input::clipboard::Clipboard::read(
        &*rig.clipboard,
        fuyu_plugin::api::Caller::default(),
        fuyu_system_input::clipboard::Read {
            kinds: Vec::new(),
            include_private: false,
            seq: None,
        },
    );
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};
    if let Poll::Ready(Ok(curr)) =
        pin!(read_back).poll(&mut Context::from_waker(Waker::noop()))
    {
        assert!(curr.private);
    }

    rig.fake.close_banner(NEW_BANNER, Closed::Expired);
    let rt_a = rig.fake.plugin().runtime_of("a@example.com").unwrap();
    assert!(rt_a.items.iter().find(|m| m.uid == 9).unwrap().unread);
}

#[test]
fn screen_lock_hides_banner_content_and_body_otp_peek_respects_lock_and_messages_bridge() {
    let builder = RigBuilder::new()
        .locale("en")
        .state(json!({
            "imported": true,
            "activeEmail": "a@example.com",
            "accounts": [
                { "email": "a@example.com", "imapHost": "imap.example.com", "enabled": true, "uidValidity": 10, "highWater": 1 }
            ]
        }));
    builder.put_account_secret("a@example.com", "sec-a");
    builder.server.set_sync(
        "a@example.com",
        Ok(make_sync_reply(
            10,
            0,
            vec![(1, true, "Init <init@example.com>", "Hello")],
        )),
    );
    let body_blob = builder.put_blob(b"Hello, your confirmation code is 918273.".to_vec());
    builder.server.set_body(
        "a@example.com",
        2,
        Ok(BackendBodyReply {
            bodystructure: None,
            body_blob_id: Some(body_blob),
            is_html: false,
            charset: String::new(),
            transfer_encoding: "7bit".into(),
            fragments: Vec::new(),
            inline_specs: Vec::new(),
            inline_blobs: Vec::new(),
            attachments: Vec::new(),
        }),
    );

    let mut rig = builder.build();
    let timer_a = format!("sync:{}", account_key("a@example.com"));

    rig.server.push_sync(
        "a@example.com",
        Ok(make_sync_reply(
            10,
            1,
            vec![
                (2, false, "Auth <auth@example.com>", "Your verification code"),
                (1, true, "Init <init@example.com>", "Hello"),
            ],
        )),
    );
    rig.fake.emit(
        TimerV1::due(),
        &Due {
            id: timer_a.clone(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );

    let unlocked_banner = rig.fake.banner(NEW_BANNER).expect("banner");
    assert!(
        unlocked_banner
            .buttons
            .iter()
            .any(|b| b.label == "Copy code 918273")
    );

    rig.fake.emit(PowerV1::lock(), &());
    let locked_banner = rig.fake.banner(NEW_BANNER).expect("locked banner");
    assert_eq!(locked_banner.title, "New email");
    assert_eq!(locked_banner.body, "1 new emails");
    assert!(!locked_banner.body.contains("verification"));
    assert_eq!(locked_banner.buttons.len(), 1);
    rig.fake.audit(&new_banner_surface());

    rig.fake.emit(PowerV1::unlock(), &());
    let restored_banner = rig.fake.banner(NEW_BANNER).expect("restored banner");
    assert_eq!(restored_banner.title, "Auth <auth@example.com>");

    let msgs = rig.messages.as_ref().unwrap();
    assert!(!msgs.posts().is_empty());

    let source_id = format!("@fuyu/mail/{}", account_key("a@example.com"));
    rig.fake.emit(
        MessagesV1::opened(),
        &Opened {
            source: source_id.clone(),
            id: "10:2".into(),
        },
    );
    assert_eq!(rig.island.asked(), vec![Some("main".into())]);
    assert_eq!(
        rig.fake.plugin().reader.as_ref().map(|r| r.id.as_str()),
        Some("10:2")
    );

    let standalone = RigBuilder::new()
        .locale("en")
        .without_messages()
        .state(json!({
            "imported": true,
            "activeEmail": "solo@example.com",
            "accounts": [
                { "email": "solo@example.com", "imapHost": "imap.example.com", "enabled": true }
            ]
        }));
    standalone.put_account_secret("solo@example.com", "sec");
    standalone.server.set_sync(
        "solo@example.com",
        Ok(make_sync_reply(
            1,
            1,
            vec![(1, false, "Solo <solo@example.com>", "Works without messages")],
        )),
    );
    let mut solo_rig = standalone.build();
    assert!(
        solo_rig
            .fake
            .texts(&page_surface())
            .join(" ")
            .contains("Works without messages")
    );

    let _ = BackendFailure::Classified(mail::health::MailError::key("error.sync"));
}
