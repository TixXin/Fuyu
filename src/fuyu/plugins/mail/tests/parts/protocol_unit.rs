use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Plugin;
use fuyu_plugin::fake::assert_texts;
use fuyu_system_base::timer::FakeTimer;
use fuyu_system_machine::secrets::name_fits;

use mail::Mail;

use mail::address::{
    MailProvider, account_key, apply_preset_domain, has_qq_help, imap_host, normalize_email,
    parse_message_id, provider_of, resolve_host, server_address, smtp_server, valid_part,
    validate_auth_code, web_url,
};
use mail::compose::{
    ComposeError, ComposeForm, clean_thread_header, reply_draft_from_headers, reply_subject,
    split_recipients, validate_and_build_rfc822,
};
use mail::health::{
    AccountHealth, ConnectionAttempt, MailError, check_proxy_supported, classify_error,
    pick_best_attempt_error, retry_delay_ms, scrub_auth_schemes, sync_interval_ms,
};
use mail::html::{
    ALLOWED_ATTRS, ALLOWED_TAGS, cid_references, replace_cid_references, sanitize_html,
};
use mail::imap::{
    FetchFragment, ID_COMMAND, InlinePartSpec, body_section_for_part, merge_fetch_fragments,
    missing_inline_parts, select_parts_from_bodystructure, server_supports_id,
    server_supports_idle, store_seen_batches, uid_set,
};
use mail::mime::{
    cut_bytes_utf8, cut_utf8, decode_rfc2047, decode_rfc2231_filename, display_header,
    numbered_file_name, parse_headers, safe_file_name,
};
use mail::otp::{find_otp, has_verification_clue};
use mail::services::{Pacer, Timer, TimerCalls};

fn dummy_pacer() -> Pacer {
    use fuyu_plugin::api::Contract;
    let fake_timer = Arc::new(FakeTimer::default());
    let wire = fuyu_system_base::timer::TimerV1::serve(fake_timer);
    let proxy: Arc<dyn Timer> = TimerCalls::proxy(wire);
    Pacer::new(proxy)
}

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};
    let mut pinned = pin!(future);
    match pinned.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("unexpected pending future in unit test"),
    }
}

#[test]
fn bilingual_texts_match_exactly() {
    assert_texts(Mail::TEXT);
}

#[test]
fn address_normalization_hosts_providers_and_keys() {
    assert_eq!(normalize_email("  Alice.Test+1@QQ.COM "), Ok("alice.test+1@qq.com".into()));
    assert!(normalize_email("").is_err());
    assert!(normalize_email("bad@domain").is_err());
    assert!(normalize_email("alice@-bad.com").is_err());
    assert!(normalize_email("alice@qq.com\r\nBcc:evil@x.com").is_err());

    assert_eq!(imap_host("user@qq.com"), "imap.qq.com");
    assert_eq!(resolve_host("user@qq.com", None), Ok("imap.qq.com".into()));
    assert_eq!(resolve_host("user@qq.com", Some("imap.qq.com:993")), Ok("imap.qq.com".into()));
    assert_eq!(
        resolve_host("user@example.com", Some("MAIL.EXAMPLE.COM:1993")),
        Ok("mail.example.com:1993".into())
    );
    assert!(resolve_host("user@qq.com", Some("imap.qq.com:0")).is_err());
    assert!(resolve_host("user@qq.com", Some("not_a_domain")).is_err());

    assert_eq!(server_address("imap.qq.com"), ("imap.qq.com", 993));
    assert_eq!(server_address("imap.example.com:1993"), ("imap.example.com", 1993));
    assert_eq!(smtp_server("u@qq.com", "imap.exmail.qq.com:993"), ("smtp.exmail.qq.com".into(), 465));
    assert_eq!(smtp_server("u@corp.com", "mail.corp.com:1993"), ("smtp.corp.com".into(), 465));

    assert_eq!(provider_of("a@foxmail.com"), Some(MailProvider::Qq));
    assert_eq!(provider_of("a@126.com"), Some(MailProvider::Netease));
    assert_eq!(provider_of("a@gmail.com"), Some(MailProvider::Gmail));
    assert_eq!(provider_of("a@hotmail.co.uk"), Some(MailProvider::Outlook));
    assert_eq!(provider_of("a@company.io"), None);

    assert_eq!(web_url(Some("a@foxmail.com")), "https://mail.qq.com/");
    assert_eq!(web_url(Some("a@163.com")), "https://mail.163.com/");
    assert_eq!(web_url(None), "https://mail.qq.com/");
    assert!(has_qq_help(""));
    assert!(has_qq_help("user@vip.qq.com"));
    assert!(!has_qq_help("user@163.com"));
    assert_eq!(apply_preset_domain("alice@old.com", "@qq.com"), "alice@qq.com");

    let key = account_key("Alice+Tag@Example.com");
    assert!(name_fits(&key));
    assert!(key.starts_with("old-"));
    assert_eq!(key, account_key("alice+tag@example.com"));

    assert!(validate_auth_code("abcd1234efgh5678").is_ok());
    assert!(validate_auth_code("").is_err());
    assert!(validate_auth_code(&"a".repeat(257)).is_err());
    assert!(validate_auth_code("bad\ncode").is_err());

    assert_eq!(parse_message_id("100:42"), Ok((100, 42)));
    assert!(parse_message_id("0:42").is_err());
    assert!(parse_message_id("100:0").is_err());
    assert!(parse_message_id("100:42 UID STORE").is_err());

    assert!(valid_part("1"));
    assert!(valid_part("1.2.3"));
    assert!(!valid_part(""));
    assert!(!valid_part("0"));
    assert!(!valid_part("1..2"));
    assert!(!valid_part("1] BODY[2"));
}

#[test]
fn mime_rfc2047_rfc2231_utf8_boundaries_and_safe_filenames() {
    let encoded = "=?UTF-8?B?5rWL6K+V?= =?UTF-8?B?6YKu5Lu2?=";
    assert_eq!(decode_rfc2047(encoded), "测试邮件");
    let qp = "=?UTF-8?Q?Hello_World=21?=";
    assert_eq!(decode_rfc2047(qp), "Hello World!");

    let raw_hdr = "From: =?UTF-8?B?5byg5LiJ?= <zhang@example.com>\r\nSubject: First line\r\n\tsecond   line\r\nDate: Fri, 15 Jan 2027 08:00:00 +0800\r\nMessage-ID: <m1@example.com>\r\n\r\n";
    let parsed = parse_headers(raw_hdr);
    assert_eq!(parsed.from, "张三 <zhang@example.com>");
    assert_eq!(parsed.subject, "First line second line");
    assert!(parsed.date_ms.is_some());
    assert_eq!(parsed.message_id, "<m1@example.com>");

    let long = "中".repeat(1200);
    let disp = display_header(&long);
    assert_eq!(disp.chars().count(), 1000);
    assert_eq!(cut_utf8("你好世界", 2), "你好");
    assert_eq!(cut_bytes_utf8("你好世界", 4), "你");

    assert_eq!(
        decode_rfc2231_filename("UTF-8''%E6%8A%A5%E8%A1%A8%202026.pdf"),
        "报表 2026.pdf"
    );
    assert_eq!(safe_file_name("CON.txt"), "_CON.txt");
    assert_eq!(safe_file_name("a/b\\c:d*e?f\"g<h>i|j.pdf"), "a_b_c_d_e_f_g_h_i_j.pdf");
    assert_eq!(safe_file_name("...   "), "attachment");
    let overlong_name = format!("{}.xlsx", "名".repeat(200));
    let safe_long = safe_file_name(&overlong_name);
    assert!(safe_long.chars().count() <= 150);
    assert!(safe_long.ends_with(".xlsx"));
    assert_eq!(numbered_file_name("report.pdf", 1), "report.pdf");
    assert_eq!(numbered_file_name("report.pdf", 2), "report (2).pdf");
}

#[test]
fn otp_detection_and_noise_masking() {
    assert_eq!(find_otp("您的登录验证码是 839201，5分钟内有效", ""), Some("839201".into()));
    assert_eq!(find_otp("Your Google verification code is G-482910", ""), Some("482910".into()));
    assert_eq!(find_otp("Security code: 391-842", ""), Some("391842".into()));
    assert_eq!(
        find_otp(
            "Account verification",
            "2026-12-25 14:30 Support: 400-800-1234 Amount: $1299.00 https://example.com/998877 Your login code is 736451.",
        ),
        Some("736451".into())
    );
    assert_eq!(find_otp("优惠码 889900 满100减20", ""), None);
    assert_eq!(find_otp("HTTP status code 500200", ""), None);
    assert!(has_verification_clue("security@service.com", "Your verification code"));
    assert!(!has_verification_clue("news@weekly.com", "This week in Rust"));
}

#[test]
fn html_sanitizer_allowlist_cid_prefix_remote_images_and_data_tables() {
    assert_eq!(ALLOWED_TAGS.len(), 30);
    assert_eq!(ALLOWED_ATTRS.len(), 8);

    let html = r#"
        <html><head><style>body{color:red}</style></head>
        <body>
            <script>alert(1)</script>
            <p onclick="evil()">Hello <a href="javascript:alert(1)">bad</a> <a href="https://example.com/docs">Docs</a></p>
            <img src="CID:image1" alt="one">
            <img src="cid:image10" alt="ten">
            <img src="https://tracker.example.com/pixel.png" alt="pixel">
            <table><tr><td>Layout A</td><td>Layout B</td></tr><tr><td>1</td><td>2</td></tr></table>
            <table><tr><th>Item</th><th>Qty</th></tr><tr><td>Apples</td><td>5</td></tr></table>
        </body></html>
    "#;

    let refs = cid_references(html);
    assert_eq!(refs, vec!["image1".to_owned(), "image10".to_owned()]);

    let mut cid_map = BTreeMap::new();
    cid_map.insert("image1".into(), "data:image/png;base64,AAAA".into());
    cid_map.insert("image10".into(), "data:image/png;base64,BBBB".into());

    let (replaced, count) = replace_cid_references(html, &cid_map);
    assert_eq!(count, 2);
    assert!(!replaced.to_ascii_lowercase().contains("cid:"));
    assert!(replaced.contains("data:image/png;base64,AAAA\""));
    assert!(replaced.contains("data:image/png;base64,BBBB\""));

    let mut pacer = dummy_pacer();
    let blocked = block_on(sanitize_html(html, false, &cid_map, &mut pacer));
    assert!(!blocked.sanitized_html.contains("<script"));
    assert!(!blocked.sanitized_html.contains("<style"));
    assert!(!blocked.sanitized_html.contains("onclick"));
    assert!(!blocked.sanitized_html.contains("javascript:"));
    assert!(!blocked.sanitized_html.contains("tracker.example.com"));
    assert_eq!(blocked.remote_image_count, 1);
    assert_eq!(blocked.inline_image_count, 2);
    assert_eq!(blocked.links.len(), 1);
    assert_eq!(blocked.links[0].url, "https://example.com/docs");
    assert_eq!(blocked.tables.len(), 1);
    assert_eq!(blocked.tables[0].headers, vec!["Item", "Qty"]);
    assert_eq!(blocked.tables[0].rows, vec![vec!["Apples", "5"]]);
    assert_eq!(blocked.sanitized_html.matches("data-mail-table=\"data\"").count(), 1);

    let allowed = block_on(sanitize_html(html, true, &cid_map, &mut pacer));
    assert!(allowed.sanitized_html.contains("https://tracker.example.com/pixel.png"));
}

#[test]
fn imap_protocol_id_sections_multipart_bodystructure_and_split_fetch() {
    let caps = vec!["IMAP4rev1".into(), "ID".into(), "IDLE".into()];
    assert!(server_supports_id(&caps));
    assert!(server_supports_idle(&caps));
    assert!(ID_COMMAND.contains("\"name\" \"fuyu\""));
    assert_eq!(body_section_for_part(Some("1.2")), "BODY.PEEK[1.2]");
    assert!(!body_section_for_part(Some("1.2")).contains("<0."));

    let bs = r#"((("TEXT" "PLAIN" ("CHARSET" "UTF-8") NIL NIL "7BIT" 42 2 NIL NIL NIL)("TEXT" "HTML" ("CHARSET" "UTF-8") NIL NIL "QUOTED-PRINTABLE" 128 5 NIL NIL NIL) "ALTERNATIVE" ("BOUNDARY" "b1") NIL NIL)("IMAGE" "PNG" ("NAME" "logo.png") "<logo@cid>" NIL "BASE64" 1024 NIL ("INLINE" NIL) NIL)("APPLICATION" "PDF" ("NAME" "spec.pdf") NIL NIL "BASE64" 4096 NIL ("ATTACHMENT" ("FILENAME*" "UTF-8''%E6%96%87%E6%A1%A3.pdf")) NIL) "MIXED" ("BOUNDARY" "b0") NIL NIL)"#;
    let selected = select_parts_from_bodystructure(bs).expect("bodystructure");
    let body = selected.body.expect("body");
    assert!(body.is_html);
    assert_eq!(body.part.as_deref(), Some("1.2"));
    assert_eq!(selected.inline_parts.len(), 1);
    assert_eq!(selected.inline_parts[0].cid, "logo@cid");
    assert_eq!(selected.inline_parts[0].part, "2");
    assert_eq!(selected.attachments.len(), 1);
    assert_eq!(selected.attachments[0].part, "3");
    assert_eq!(selected.attachments[0].name, "文档.pdf");

    let fragments = vec![
        FetchFragment {
            uid: Some(88),
            section: "BODY[1.2]".into(),
            data: b"<p>Hello</p>".to_vec(),
        },
        FetchFragment {
            uid: None,
            section: "BODY[2]".into(),
            data: b"PNGDATA".to_vec(),
        },
    ];
    let merged = merge_fetch_fragments(88, &fragments);
    assert_eq!(merged.sections.get("BODY[1.2]").unwrap(), b"<p>Hello</p>");
    assert_eq!(merged.sections.get("BODY[2]").unwrap(), b"PNGDATA");
    let specs = vec![
        InlinePartSpec {
            part: "2".into(),
            cid: "c2".into(),
            mime_type: "image/png".into(),
            encoding: "7bit".into(),
            size_bytes: 7,
        },
        InlinePartSpec {
            part: "3".into(),
            cid: "c3".into(),
            mime_type: "image/png".into(),
            encoding: "7bit".into(),
            size_bytes: 10,
        },
    ];
    assert_eq!(missing_inline_parts(&specs, &merged), vec!["3".to_owned()]);

    let many_uids: Vec<u32> = (1..=1205).collect();
    let batches = store_seen_batches(&many_uids);
    assert_eq!(batches.len(), 3);
    assert_eq!(batches[0].len(), 500);
    assert_eq!(batches[1].len(), 500);
    assert_eq!(batches[2].len(), 205);
    assert_eq!(uid_set(&[10, 11]), "10,11");
}

#[test]
fn compose_validation_reply_headers_and_injection_defense() {
    assert_eq!(
        split_recipients("a@x.com, b@x.com；c@x.com\nd@x.com"),
        vec!["a@x.com", "b@x.com", "c@x.com", "d@x.com"]
    );
    assert_eq!(reply_subject("Hello"), "Re: Hello");
    assert_eq!(reply_subject("re: Hello"), "re: Hello");
    assert_eq!(reply_subject("回复：周报"), "回复：周报");
    assert!(clean_thread_header("<id@x.com>\r\nBcc:evil@x.com").is_none());

    let hdrs = parse_headers(
        "From: NoReply <noreply@example.com>\r\nReply-To: Support Team <support@example.com>\r\nSubject: Ticket 42\r\nMessage-ID: <m42@example.com>\r\nReferences: <m1@example.com>\r\n\r\n",
    );
    let draft = reply_draft_from_headers(&hdrs).unwrap();
    assert_eq!(draft.to, "support@example.com");
    assert_eq!(draft.subject, "Re: Ticket 42");
    assert_eq!(draft.thread.in_reply_to.as_deref(), Some("<m42@example.com>"));
    assert_eq!(
        draft.thread.references.as_deref(),
        Some("<m1@example.com> <m42@example.com>")
    );

    let mut form = ComposeForm {
        from: "me@example.com".into(),
        to: "bob@example.com".into(),
        cc: String::new(),
        subject: "Hi\r\nBcc: attacker@evil.com".into(),
        body: "Hello Bob".into(),
        ..ComposeForm::default()
    };
    assert_eq!(
        validate_and_build_rfc822("me@example.com", &form),
        Err(ComposeError::Key("error.subject"))
    );
    form.subject = "Clean subject".into();
    let too_many: Vec<String> = (0..21).map(|i| format!("u{i}@example.com")).collect();
    form.to = too_many.join(", ");
    assert_eq!(
        validate_and_build_rfc822("me@example.com", &form),
        Err(ComposeError::Key("error.tooManyRecipients"))
    );
    form.to = "bob@example.com".into();
    form.body = "x".repeat(200 * 1024 + 1);
    assert_eq!(
        validate_and_build_rfc822("me@example.com", &form),
        Err(ComposeError::Key("error.bodyLong"))
    );
    form.body = "Hello Bob".into();
    let built = validate_and_build_rfc822("me@example.com", &form).unwrap();
    assert!(built.rfc822.contains("From: me@example.com\r\n"));
    assert!(built.rfc822.contains("To: bob@example.com\r\n"));
}

#[test]
fn error_classification_scrubbing_best_attempt_and_health_thresholds() {
    assert_eq!(
        check_proxy_supported(Some("https://proxy.corp.local:8443")),
        Err(MailError::key("error.proxyTls"))
    );
    assert!(check_proxy_supported(Some("http://127.0.0.1:7890")).is_ok());
    assert!(check_proxy_supported(Some("socks5://127.0.0.1:1080")).is_ok());

    let rate = classify_error(
        "IMAP LOGIN",
        "A1 NO Login frequency limited, please try again later",
        "imap.qq.com",
        993,
        false,
        false,
        &["my-secret"],
    );
    assert_eq!(rate.code_key(), "error.rateLimited");
    assert!(!rate.is_auth_failure());

    let auth = classify_error(
        "IMAP LOGIN",
        "A1 NO [AUTHENTICATIONFAILED] Invalid credentials",
        "imap.qq.com",
        993,
        false,
        false,
        &[],
    );
    assert_eq!(auth.code_key(), "error.imapRefused");
    assert!(auth.is_auth_failure());

    let scrubbed = scrub_auth_schemes(
        "connect http://user:topsecret@proxy.local:8080/path?token=abc123&code=xyz for alice@qq.com Bearer jwt_val my_auth_pw",
        &["my_auth_pw"],
    );
    assert!(!scrubbed.contains("topsecret"));
    assert!(!scrubbed.contains("abc123"));
    assert!(!scrubbed.contains("xyz"));
    assert!(!scrubbed.contains("alice@qq.com"));
    assert!(!scrubbed.contains("jwt_val"));
    assert!(!scrubbed.contains("my_auth_pw"));

    let attempts = vec![
        ConnectionAttempt {
            skipped_https_proxy: true,
            ipv6_unreachable: false,
            error: MailError::key("error.proxyTls"),
        },
        ConnectionAttempt {
            skipped_https_proxy: false,
            ipv6_unreachable: true,
            error: MailError::key("error.offline"),
        },
        ConnectionAttempt {
            skipped_https_proxy: false,
            ipv6_unreachable: false,
            error: MailError::key("error.timeout"),
        },
    ];
    assert_eq!(pick_best_attempt_error(&attempts).code_key(), "error.timeout");

    assert_eq!(retry_delay_ms(1), 5_000);
    assert_eq!(retry_delay_ms(2), 15_000);
    assert_eq!(retry_delay_ms(3), 30_000);
    assert_eq!(retry_delay_ms(4), 60_000);
    assert_eq!(retry_delay_ms(5), 120_000);
    assert_eq!(retry_delay_ms(6), 300_000);
    assert_eq!(retry_delay_ms(99), 300_000);
    assert_eq!(sync_interval_ms(true, false), 60_000);
    assert_eq!(sync_interval_ms(true, true), 5_000);
    assert_eq!(sync_interval_ms(false, false), 5_000);

    let mut h_auth = AccountHealth::default();
    assert!(h_auth.record_failure(&MailError::key("error.imapRefused"), 1_000));
    assert!(!h_auth.record_failure(&MailError::key("error.imapRefused"), 2_000));

    let mut h_net = AccountHealth::default();
    for i in 0..10 {
        assert!(!h_net.record_failure(&MailError::key("error.offline"), i * 60_000));
    }
    assert_eq!(h_net.consecutive_failures, 0);

    let t0 = 1_000_000u64;
    for i in 1..=7 {
        assert!(!h_net.record_failure(&MailError::key("error.timeout"), t0 + i * 5 * 60_000));
    }
    assert!(!h_net.record_failure(&MailError::key("error.timeout"), t0 + 29 * 60_000));
    let mut h_net2 = AccountHealth::default();
    for i in 0..7 {
        assert!(!h_net2.record_failure(&MailError::key("error.timeout"), t0 + i * 60_000));
    }
    assert!(h_net2.record_failure(&MailError::key("error.timeout"), t0 + 30 * 60_000));
    assert!(!h_net2.record_failure(&MailError::key("error.timeout"), t0 + 35 * 60_000));
    assert!(h_net2.record_success());
}

#[test]
fn no_mix_of_marks_and_chinese_breaks_the_reader() {
    const BITS: [&str; 24] = [
        "我", "<p>", "</p>", "<", ">", "=", "\"", "'", "cid:", "<a href=", "http://", "hé", "&", "&#x4e2d;",
        "&amp", ";", "<img src=", "/", " ", "<!--", "-->", "<table><tr><th>", "data:image/", "=?gbk?B?",
    ];
    let pictures = BTreeMap::from([("我".to_owned(), "data:image/png;base64,AA==".to_owned())]);
    let mut seed = 7_u32;
    let mut pacer = dummy_pacer();
    for _ in 0..4000 {
        let mut text = String::new();
        for _ in 0..12 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            text.push_str(BITS[(seed >> 16) as usize % BITS.len()]);
        }
        let _ = block_on(sanitize_html(&text, true, &pictures, &mut pacer));
        let _ = cid_references(&text);
        let _ = display_header(&text);
        let _ = decode_rfc2231_filename(&text);
        let _ = scrub_auth_schemes(&text, &["x"]);
        let _ = classify_error("", &text, "h", 1, false, false, &[]);
        let _ = find_otp(&text, &text);
        let _ = reply_draft_from_headers(&parse_headers(&format!("From: a@b.test\nSubject: a{text}")));
    }
}
