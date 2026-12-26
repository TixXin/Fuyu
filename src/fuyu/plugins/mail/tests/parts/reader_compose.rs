use fuyu_contracts_island::Hold;
use serde_json::json;

use mail::backend::{BackendBodyReply, BackendFailure};
use mail::imap::{AttachmentMeta, FetchFragment, InlinePartSpec};

use super::rig::{RigBuilder, make_sync_reply, page_surface};

#[test]
fn reader_sanitization_remote_toggle_split_fetch_attachments_and_re_rendered_links() {
    let builder = RigBuilder::new()
        .locale("en")
        .state(json!({
            "imported": true,
            "activeEmail": "me@example.com",
            "accounts": [
                { "email": "me@example.com", "imapHost": "imap.example.com", "enabled": true }
            ]
        }));
    builder.put_account_secret("me@example.com", "sec-1");
    builder.server.set_sync(
        "me@example.com",
        Ok(make_sync_reply(
            100,
            1,
            vec![(55, false, "Alice <alice@example.com>", "Quarterly Report")],
        )),
    );

    let html_bytes = br#"
        <div>
            <p>Read the report at <a href="https://example.com/q4">Q4 Portal</a>.</p>
            <img src="CID:chart1" alt="Chart">
            <img src="https://cdn.example.com/banner.png" alt="RemoteBanner">
            <table><tr><th>Metric</th><th>Value</th></tr><tr><td>Revenue</td><td>120</td></tr></table>
        </div>
    "#
    .to_vec();

    let missing_inline_blob = builder.put_blob(b"PNG_BYTES_FOR_CHART".to_vec());
    builder
        .server
        .set_inline("me@example.com", 55, "2", Ok(("image/png".into(), missing_inline_blob)));

    let att_blob = builder.put_blob(b"PDF_CONTENT_HERE".to_vec());
    builder
        .server
        .set_attachment("me@example.com", 55, "3", Ok(att_blob));
    builder
        .fs
        .put("C:/Users/test/Downloads/report.pdf", b"existing");

    builder.server.set_body(
        "me@example.com",
        55,
        Ok(BackendBodyReply {
            bodystructure: None,
            body_blob_id: None,
            is_html: true,
            charset: String::new(),
            transfer_encoding: "7bit".into(),
            fragments: vec![FetchFragment {
                uid: Some(55),
                section: "BODY[1]".into(),
                data: html_bytes,
            }],
            inline_specs: vec![InlinePartSpec {
                part: "2".into(),
                cid: "chart1".into(),
                mime_type: "image/png".into(),
                encoding: "7bit".into(),
                size_bytes: 19,
            }],
            inline_blobs: Vec::new(),
            attachments: vec![AttachmentMeta {
                part: "3".into(),
                name: "report.pdf".into(),
                mime_type: "application/pdf".into(),
                encoding: "base64".into(),
                size_bytes: 16,
            }],
        }),
    );

    let mut rig = builder.build();
    let page = page_surface();

    rig.fake.tap(&page, "100:55");
    rig.fake.audit(&page);

    let rt = rig.fake.plugin().runtime_of("me@example.com").unwrap();
    assert!(rt.items[0].unread);
    assert!(rig.server.marked_single().is_empty());

    let texts = rig.fake.texts(&page).join(" ");
    assert!(texts.contains("1 remote images blocked"));
    assert!(texts.contains("1 inline images loaded"));
    assert!(texts.contains("Revenue"));

    rig.fake.click(&page, "Load remote images");
    rig.fake.audit(&page);
    assert!(rig.fake.texts(&page).join(" ").contains("Block remote images"));

    rig.fake.click(&page, "Open link");
    assert_eq!(rig.shell.opened(), vec!["https://example.com/q4"]);

    rig.fake.click(&page, "Save");
    let saved_blobs = rig.blob.saved();
    assert_eq!(saved_blobs.len(), 1);
    assert_eq!(saved_blobs[0].path, "C:/Users/test/Downloads/report (2).pdf");
    assert_eq!(
        rig.shell.revealed(),
        vec![vec!["C:/Users/test/Downloads/report (2).pdf".to_owned()]]
    );

    rig.fake.click(&page, "Mark as read");
    assert_eq!(
        rig.server.marked_single(),
        vec![("me@example.com".to_owned(), 55)]
    );
    assert!(!rig.fake.plugin().runtime_of("me@example.com").unwrap().items[0].unread);
}

#[test]
fn compose_island_hold_send_failure_preserves_draft_and_stale_reply_draft_discarded() {
    let builder = RigBuilder::new()
        .locale("en")
        .state(json!({
            "imported": true,
            "activeEmail": "me@qq.com",
            "accounts": [
                { "email": "me@qq.com", "imapHost": "imap.qq.com", "enabled": true }
            ]
        }));
    builder.put_account_secret("me@qq.com", "sec-qq");
    builder.server.set_sync(
        "me@qq.com",
        Ok(make_sync_reply(
            10,
            2,
            vec![
                (2, false, "Bob <bob@example.com>", "Second Mail"),
                (1, false, "Alice <alice@example.com>", "First Mail"),
            ],
        )),
    );
    let b1 = builder.put_blob(b"First mail body".to_vec());
    let b2 = builder.put_blob(b"Second mail body".to_vec());
    for (uid, bid) in [(1u32, b1), (2u32, b2)] {
        builder.server.set_body(
            "me@qq.com",
            uid,
            Ok(BackendBodyReply {
                bodystructure: None,
                body_blob_id: Some(bid),
                is_html: false,
                charset: String::new(),
                transfer_encoding: "7bit".into(),
                fragments: Vec::new(),
                inline_specs: Vec::new(),
                inline_blobs: Vec::new(),
                attachments: Vec::new(),
            }),
        );
    }
    builder.server.set_reply_headers(
        "me@qq.com",
        1,
        Ok("From: Alice <alice@example.com>\r\nReply-To: reply-alice@example.com\r\nSubject: First Mail\r\nMessage-ID: <m1@example.com>\r\n\r\n".into()),
    );

    let mut rig = builder.build();
    let page = page_surface();

    rig.fake.tap(&page, "10:1");
    rig.fake.click(&page, "Reply");
    rig.fake.audit(&page);
    assert_eq!(
        rig.island.held(),
        vec![Hold {
            page: "main".into(),
            held: true,
        }]
    );
    let compose = rig.fake.plugin().compose.as_ref().expect("compose form");
    assert_eq!(compose.to, "reply-alice@example.com");
    assert_eq!(compose.subject, "Re: First Mail");

    rig.server.set_send_result(
        "me@qq.com",
        Err(BackendFailure::Raw {
            step: "SMTP DATA".into(),
            message: "535 Authentication failed".into(),
            via_proxy: false,
        }),
    );
    rig.fake.type_into(&page, "compose-body", "My important draft text");
    rig.fake.click(&page, "Send");
    assert_eq!(
        rig.fake.plugin().compose.as_ref().map(|c| c.body.as_str()),
        Some("My important draft text")
    );
    assert!(
        rig.fake
            .texts(&page)
            .join(" ")
            .contains("server refused sending")
    );

    rig.server.set_send_result("me@qq.com", Ok(()));
    rig.fake.click(&page, "Send");
    assert!(rig.fake.plugin().compose.is_none());
    assert_eq!(
        rig.island.held().last(),
        Some(&Hold {
            page: "main".into(),
            held: false,
        })
    );
    assert_eq!(rig.server.sent_mails().len(), 1);
    assert_eq!(rig.server.sent_mails()[0].smtp_host, "smtp.qq.com");
    assert_eq!(rig.server.sent_mails()[0].smtp_port, 465);

    rig.fake.click(&page, "Back");
    rig.fake.tap(&page, "10:2");
    let stale_act = mail::Act::ReplyDraftLoaded {
        email: "me@qq.com".into(),
        id: "10:1".into(),
        generation: 0,
        result: Ok(mail::compose::ReplyDraft {
            to: "late@example.com".into(),
            subject: "Re: Stale".into(),
            thread: mail::compose::ReplyThread::default(),
        }),
    };
    rig.fake.act(
        &page,
        fuyu_plugin::api::UserAct {
            action: fuyu_plugin::view::Action::of(&stale_act),
            ..fuyu_plugin::api::UserAct::default()
        },
    );
    assert!(rig.fake.plugin().compose.is_none());
    assert_eq!(
        rig.fake.plugin().reader.as_ref().map(|r| r.id.as_str()),
        Some("10:2")
    );
}
