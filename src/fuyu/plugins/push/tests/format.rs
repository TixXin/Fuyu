use fuyu_contracts_agents::Session;
use push::config::{
    Channel, ChatTarget, Events, HostChats, MAX_LEGACY_BYTES, PushConfig, is_away, is_away_lock_only,
};
use push::format::{
    chat_body, chat_notice_text, chat_text, project_of, provider_label, session_title,
    should_skip_chat_for_entrypoint, takeover_commands,
};
use push::queue::EventKind;
use push::redact::redact_sensitive;

#[test]
fn redacts_tokens_keys_passwords_url_credentials_and_emails() {
    assert_eq!(
        redact_sensitive("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secret"),
        "Authorization: Bearer [REDACTED]"
    );
    assert_eq!(
        redact_sensitive("GET https://alice:my-pass@dav.example.com/cal?api_key=abc123&token=xyz789"),
        "GET https://[REDACTED]@dav.example.com/cal?api_key=[REDACTED]&token=[REDACTED]"
    );
    assert_eq!(
        redact_sensitive(r#"{"password":"s3cr3t","client_secret":"top-secret","ok":true}"#),
        r#"{"password":"[REDACTED]","client_secret":"[REDACTED]","ok":true}"#
    );
    assert_eq!(
        redact_sensitive("failed for sk-proj-1234567890abcdef and ghp_1234567890abcdef"),
        "failed for [REDACTED] and [REDACTED]"
    );
    assert_eq!(
        redact_sensitive("mail login failed for alice.smith+1@example.com (timeout)"),
        "mail login failed for [REDACTED_EMAIL] (timeout)"
    );
    assert_eq!(
        redact_sensitive(r#"password="\"中文secret""#),
        r#"password="[REDACTED]""#
    );
}

#[test]
fn redaction_preserves_paths_scoped_ids_utf8_and_is_idempotent() {
    let win = r"Error at C:\Users\alice\.fuyu\plugins\@fuyu\push\index.rs:12 hotkey=Ctrl+K";
    assert_eq!(redact_sensitive(win), win);
    let mac = "failed loading @fuyu/push from /Users/alice/.fuyu/plugins (exit=1)";
    assert_eq!(redact_sensitive(mac), mac);
    let utf8 = "中文报错：token=secret123 邮箱 user@qq.com 路径 /Users/测试/.fuyu";
    assert_eq!(
        redact_sensitive(utf8),
        "中文报错：token=[REDACTED] 邮箱 [REDACTED_EMAIL] 路径 /Users/测试/.fuyu"
    );
    for raw in [
        "token=abc123 Authorization: Bearer eyJ.secret Basic dXNlcjpwdw==",
        "GET https://alice:pw@dav.example.com/cal?api_key=abc&token=xyz",
        r#"{"password":"s3cr3t","auth":"alice@example.com"}"#,
    ] {
        let once = redact_sensitive(raw);
        assert_eq!(redact_sensitive(&once), once);
    }
    let huge = format!("{} token=secret999", "a".repeat(32_000));
    let out = redact_sensitive(&huge);
    assert!(out.len() <= 16 * 1024 + 32);
    assert!(!out.contains("secret999"));
}

#[test]
fn redaction_masks_secrets_straddling_16kb_cutoff_and_handles_4mb_input() {
    let straddle_token = format!("{} sk-LiveSecretKey1234567890abcdef", "a".repeat(16_372));
    let out_token = redact_sensitive(&straddle_token);
    assert!(!out_token.contains("LiveSecret"), "{out_token}");
    assert!(out_token.ends_with("[REDACTED]"), "{out_token}");

    let straddle_url = format!("{} https://alice:SuperSecretPw@example.com/cal", "a".repeat(16_369));
    let out_url = redact_sensitive(&straddle_url);
    assert!(!out_url.contains("SuperSecret"), "{out_url}");
    assert!(!out_url.contains("alice:"), "{out_url}");

    let straddle_email = format!("{} alice.secret@example.com", "a".repeat(16_374));
    let out_email = redact_sensitive(&straddle_email);
    assert!(!out_email.contains("alice.secret"), "{out_email}");
    assert!(out_email.ends_with("[REDACTED_EMAIL]"), "{out_email}");

    let four_mb = format!("token=mySecretKey123 {}", "b".repeat(4 * 1024 * 1024));
    let redacted_4mb = redact_sensitive(&four_mb);
    assert!(!redacted_4mb.contains("mySecretKey123"));
    assert!(redacted_4mb.starts_with("token=[REDACTED] "));
    assert!(redacted_4mb.len() <= 16 * 1024 + 32);

    let chat_4mb = chat_text(None, "repo", "done", &four_mb, &[], "", "feishu");
    assert!(!chat_4mb.contains("mySecretKey123"));
    assert!(chat_4mb.chars().count() <= 700);
}

#[test]
fn session_title_uses_project_name_for_lanes_and_worktrees_and_never_leaks_last_prompt() {
    assert_eq!(project_of("/Users/me/fuyu/").as_deref(), Some("fuyu"));
    assert_eq!(project_of(r"E:\Projects\fuyu").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/w/fuyu-lanes/3").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/w/fuyu-lane-12").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/w/fuyu/.claude/worktrees/brave-fox").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/"), None);
    assert_eq!(project_of(""), None);

    let untitled_with_prompt = Session {
        agent: "claudeCode".into(),
        title: String::new(),
        last_prompt: "my private prompt content".into(),
        folder: "/w/fuyu-lanes/3".into(),
        ..Session::default()
    };
    assert_eq!(session_title(&untitled_with_prompt), "fuyu");

    let no_folder_with_prompt = Session {
        agent: "codex".into(),
        title: "   ".into(),
        last_prompt: "another private prompt".into(),
        folder: "/".into(),
        ..Session::default()
    };
    assert_eq!(session_title(&no_folder_with_prompt), "Codex");
}

#[test]
fn chat_message_masks_secrets_once_and_leaves_takeover_commands_alone() {
    let commands = vec!["/cd /work".to_owned()];
    let sent = chat_text(
        None,
        "token=abc123",
        "done",
        "curl -H 'Authorization: Bearer abc.def' sk-proj-1234567890abcdef",
        &commands,
        "Take over:",
        "discord",
    );
    for secret in ["abc123", "abc.def", "sk-proj-1234567890abcdef"] {
        assert!(!sent.contains(secret), "{sent}");
    }
    assert!(sent.starts_with("🔔 token=[REDACTED] · done\n"), "{sent}");
    assert!(sent.ends_with("`/cd /work`"), "{sent}");

    let cut = chat_text(
        None,
        "T",
        "done",
        &format!("{} sk-proj-1234567890abcdef", "x".repeat(585)),
        &[],
        "",
        "feishu",
    );
    assert!(!cut.contains("sk-proj"), "{cut}");

    let masked_once = chat_text(None, "token=abc123", "done", "", &[], "", "feishu");
    assert_eq!(masked_once, "🔔 token=[REDACTED] · done");

    let remote = chat_text(Some("zcm6"), "repo", "done", "ok", &[], "", "telegram");
    assert_eq!(remote, "🔔 zcm6 · repo · done\nok");
}

#[test]
fn chat_truncation_closes_code_fences_and_formats_commands_by_platform() {
    let commands = vec!["/cd /work".to_owned(), "/switch 01234567".to_owned()];
    assert_eq!(
        chat_text(None, "T", "done", "body", &commands, "Take over:", "discord"),
        "🔔 T · done\nbody\nTake over:\n`/cd /work`\n`/switch 01234567`"
    );
    assert_eq!(
        chat_text(None, "T", "done", "body", &commands, "Take over:", "telegram"),
        "🔔 T · done\nbody\nTake over:\n```bash\n/cd /work\n```\n```bash\n/switch 01234567\n```"
    );
    let long_fence = format!("```\n{}", "x".repeat(700));
    assert!(chat_notice_text("T", &long_fence, "feishu").ends_with("…\n```"));
    let discord_body = "d".repeat(2000);
    assert_eq!(chat_notice_text("T", &discord_body, "discord"), format!("🔔 T\n{discord_body}"));
    let discord_over = "d".repeat(4000);
    assert!(chat_notice_text("T", &discord_over, "discord").ends_with('…'));
}

#[test]
fn takeover_commands_and_title_only_and_sdk_cli_rules() {
    assert_eq!(
        takeover_commands("claudeCode", "0123456789abcdef", "/work", Some("claudecode")),
        ["/cd /work", "/switch 01234567"]
    );
    assert!(takeover_commands("claudeCode", "0123456789abcdef", "/work", Some("codex")).is_empty());
    assert!(takeover_commands("claudeCode", "0123456789abcdef", "/work", None).is_empty());
    assert_eq!(
        takeover_commands("codex", "0123456789abcdef", "/work", Some("codex")),
        ["/cd /work", "/switch 01234567"]
    );
    assert!(takeover_commands("qoder", "0123456789abcdef", "/work", None).is_empty());
    assert!(takeover_commands("codex", "0123456789abcdef", "", Some("codex")).is_empty());

    assert_eq!(chat_body(EventKind::Waiting, "Bash: ls", Some("Which?"), false), "Which?");
    assert_eq!(chat_body(EventKind::Waiting, "Bash: ls", None, false), "Bash: ls");
    assert_eq!(chat_body(EventKind::Failed, "error details", Some("Which?"), false), "error details");
    assert_eq!(chat_body(EventKind::Waiting, "Bash: ls", Some("Which?"), true), "");
    assert_eq!(chat_body(EventKind::Completed, "secret reply", None, true), "");

    assert!(should_skip_chat_for_entrypoint("claudeCode", Some("sdk-cli")));
    assert!(!should_skip_chat_for_entrypoint("claudeCode", Some("cli")));
    assert!(!should_skip_chat_for_entrypoint("codex", Some("sdk-cli")));
    assert_eq!(provider_label("claudeCode"), "Claude Code");
    assert_eq!(provider_label("codex"), "Codex");
    assert_eq!(provider_label("custom"), "custom");
}

#[test]
fn legacy_settings_normalization_oversized_fallback_and_host_routing() {
    let default = PushConfig::from_legacy_raw(None);
    assert!(!default.enabled);
    assert_eq!(default.channel, Channel::Bark);
    assert_eq!(default.away_minutes, 5);
    assert!(!default.title_only);
    assert_eq!(default.events, Events::default());

    let oversized = format!("{{\"enabled\":true,\"pad\":\"{}\"}}", "x".repeat(4 * 1024 * 1024));
    assert!(oversized.len() > MAX_LEGACY_BYTES);
    assert_eq!(PushConfig::from_legacy_raw(Some(&oversized)), PushConfig::default());

    let bad = PushConfig::from_legacy_raw(Some(
        r#"{"enabled":true,"server":"  http://nas:8080 ","events":{"completed":false,"extra":true},"awayMinutes":7,"channel":"sms"}"#,
    ));
    assert!(bad.enabled);
    assert_eq!(bad.server, "http://nas:8080");
    assert_eq!(bad.away_minutes, 5);
    assert_eq!(bad.channel, Channel::Bark);
    assert!(bad.events.waiting && !bad.events.completed && bad.events.failed);
    assert!(!bad.events.quota_low && bad.events.quota_reset && bad.events.official_reset);

    let single = PushConfig::from_legacy_raw(Some(
        r#"{"channel":"ccConnect","ccConnect":{"project":" pc ","chats":["telegram:1:1","telegram:1:1","nope",7]}}"#,
    ));
    assert_eq!(single.channel, Channel::CcConnect);
    assert_eq!(
        single.cc_connect.get(""),
        Some(&HostChats {
            chats: vec![ChatTarget {
                project: "pc".into(),
                key: "telegram:1:1".into(),
                agent: Some("claudecode".into()),
            }],
            via_local: false,
        })
    );

    let multi = PushConfig::from_legacy_raw(Some(
        r#"{"mutedHosts":["muted","muted",3],"ccConnect":{"":{"chats":[{"project":"pc","key":"telegram:1:1"}]},"zcm6":{"chats":[{"project":"zcm6","key":"telegram:1:1"}]},"nas":{"viaLocal":true}}}"#,
    ));
    assert_eq!(multi.muted_hosts, ["muted"]);
    let r_zcm6 = multi.route("zcm6");
    assert_eq!((r_zcm6.via.as_str(), r_zcm6.takeover, r_zcm6.chats.len()), ("zcm6", true, 1));
    let r_nas = multi.route("nas");
    assert_eq!((r_nas.via.as_str(), r_nas.takeover, r_nas.chats[0].project.as_str()), ("", false, "pc"));
    let r_other = multi.route("other");
    assert_eq!((r_other.via.as_str(), r_other.takeover, r_other.chats[0].project.as_str()), ("", false, "pc"));
    let r_local = multi.route("");
    assert_eq!((r_local.via.as_str(), r_local.takeover, r_local.chats[0].project.as_str()), ("", true, "pc"));

    assert!(is_away(0, false, Some(0)));
    assert!(is_away(5, true, Some(0)));
    assert!(!is_away(5, false, Some(299)));
    assert!(is_away(5, false, Some(300)));
    assert!(is_away(5, false, None));
    assert!(is_away_lock_only(0, false));
    assert!(is_away_lock_only(5, true));
    assert!(!is_away_lock_only(5, false));
}
