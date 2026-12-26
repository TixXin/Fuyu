use fuyu_contracts_ai::codes;
use fuyu_plugin::Failure;
use text_actions::actions::{
    AiAction, Availability, BuiltInAction, MAX_QUESTION_CHARS, MAX_SEARCH_QUERY, MAX_SENT_TEXT, MAX_TODO_NOTE, MAX_TODO_TITLE, Problem,
    ai_request, built_in_actions, custom_question_request, default_action_from_setting, is_cut_for_ai, problem_of, search_query_of,
    take_bytes_safe, take_safe, todo_of,
};

#[test]
fn built_in_actions_keep_order_and_drop_unavailable() {
    let all = Availability { translate: true, ai: true, ask: true, todo: true, search: true };
    assert_eq!(
        built_in_actions(all),
        [
            BuiltInAction::Translate,
            BuiltInAction::Explain,
            BuiltInAction::Summarize,
            BuiltInAction::Rewrite,
            BuiltInAction::Ask,
            BuiltInAction::Todo,
            BuiltInAction::Search,
        ]
    );
    assert_eq!(
        built_in_actions(Availability { ai: false, ask: false, ..all }),
        [BuiltInAction::Translate, BuiltInAction::Todo, BuiltInAction::Search]
    );
    assert_eq!(
        built_in_actions(Availability { translate: false, ai: false, ask: false, todo: true, search: false }),
        [BuiltInAction::Todo]
    );
    assert!(built_in_actions(Availability::default()).is_empty());
}

#[test]
fn default_action_setting_maps_known_values_only() {
    assert_eq!(default_action_from_setting("none"), None);
    assert_eq!(default_action_from_setting("translate"), Some(BuiltInAction::Translate));
    assert_eq!(default_action_from_setting("explain"), Some(BuiltInAction::Explain));
    assert_eq!(default_action_from_setting("summarize"), Some(BuiltInAction::Summarize));
    assert_eq!(default_action_from_setting("rewrite"), Some(BuiltInAction::Rewrite));
    assert_eq!(default_action_from_setting("unknown"), None);
}

#[test]
fn ai_request_uses_locale_prompt_and_truncates_at_limit() {
    let (zh, cut) = ai_request(AiAction::Summarize, "  一段需要总结的话  ", "zh-CN");
    assert!(!cut);
    assert_eq!(zh.messages.len(), 1);
    assert_eq!(zh.messages[0].text, "一段需要总结的话");
    assert!(zh.system.as_deref().unwrap_or_default().contains("简体中文"));

    let (en, _) = ai_request(AiAction::Rewrite, "teh text", "en");
    assert!(en.system.as_deref().unwrap_or_default().contains("Rewrite"));
    assert_ne!(ai_request(AiAction::Explain, "x", "en").0.system, en.system);

    let long = "长".repeat(MAX_SENT_TEXT + 10);
    let (capped, was_cut) = ai_request(AiAction::Explain, &long, "zh-CN");
    assert!(was_cut);
    assert_eq!(capped.messages[0].text.chars().count(), MAX_SENT_TEXT);
    assert!(is_cut_for_ai(&long));
    assert!(!is_cut_for_ai(&"长".repeat(MAX_SENT_TEXT)));
}

#[test]
fn take_safe_never_splits_flags_zwj_emoji_or_modifiers() {
    assert_eq!(take_safe("ab🇨🇳", 3), ("ab", true));
    assert_eq!(take_safe("ab🇨🇳", 4), ("ab🇨🇳", false));
    assert_eq!(take_safe("🇨🇳🇺🇸", 3), ("🇨🇳", true));

    let family = "a👨‍👩‍👧b";
    assert_eq!(take_safe(family, 2), ("a", true));
    assert_eq!(take_safe(family, 3), ("a", true));
    assert_eq!(take_safe(family, 4), ("a", true));
    assert_eq!(take_safe(family, 5), ("a", true));
    assert_eq!(take_safe(family, 6), ("a👨‍👩‍👧", true));

    assert_eq!(take_safe("a👍🏽b", 2), ("a", true));
    assert_eq!(take_safe("a👍🏽b", 3), ("a👍🏽", true));
    assert_eq!(take_safe("ae\u{0301}b", 2), ("a", true));
    assert_eq!(take_safe("a❤️b", 2), ("a", true));

    let (bytes_cut, cut) = take_bytes_safe("a🇨🇳", 5);
    assert!(cut);
    assert_eq!(bytes_cut, "a");
}

#[test]
fn custom_question_request_bounds_question_and_selection() {
    let long_q = "问".repeat(MAX_QUESTION_CHARS + 20);
    let long_s = "文".repeat(MAX_SENT_TEXT + 5);
    let (ask, cut) = custom_question_request(&long_q, &long_s, "zh-CN");
    assert!(cut);
    assert!(ask.system.as_deref().unwrap_or_default().contains("浮屿"));
    let body = &ask.messages[0].text;
    assert!(body.starts_with(&"问".repeat(MAX_QUESTION_CHARS)));
    assert!(!body.starts_with(&"问".repeat(MAX_QUESTION_CHARS + 1)));
    assert!(body.contains(&"文".repeat(MAX_SENT_TEXT)));

    let (en_ask, en_cut) = custom_question_request("Why?", "Rust borrow checker", "en");
    assert!(!en_cut);
    assert!(en_ask.system.as_deref().unwrap_or_default().contains("Fuyu"));
    assert!(en_ask.messages[0].text.contains("Why?"));
    assert!(en_ask.messages[0].text.contains("Rust borrow checker"));
}

#[test]
fn todo_of_extracts_title_and_note() {
    assert_eq!(todo_of("   \n  \t "), None);

    let single = todo_of("  买牛奶  ").expect("todo");
    assert_eq!(single.title, "买牛奶");
    assert_eq!(single.note, None);
    assert_eq!(single.source.as_deref(), Some("text-actions"));

    let multi = todo_of("\n明天交周报\n\n  记得附上数据\n").expect("todo");
    assert_eq!(multi.title, "明天交周报");
    assert_eq!(multi.note.as_deref(), Some("明天交周报\n记得附上数据"));

    let long = todo_of(&"字".repeat(300)).expect("todo");
    assert_eq!(long.title.chars().count(), MAX_TODO_TITLE);
    assert!(long.title.ends_with('…'));
    assert_eq!(long.note.as_deref().map(|note| note.chars().count()), Some(300));

    let huge = todo_of(&"字".repeat(MAX_TODO_NOTE + 200)).expect("todo");
    assert_eq!(huge.note.as_deref().map(|note| note.chars().count()), Some(MAX_TODO_NOTE));
}

#[test]
fn search_query_collapses_whitespace_and_caps_length() {
    assert_eq!(search_query_of("  hello\n  world\t again "), "hello world again");
    assert_eq!(search_query_of(&"a".repeat(800)).chars().count(), MAX_SEARCH_QUERY);
}

#[test]
fn problem_classification_maps_setup_off_cutoff_and_generic_errors() {
    assert_eq!(problem_of(&Failure::new(codes::NO_KEY, "missing")), Problem::NotConfigured { detail: String::new() });
    assert_eq!(problem_of(&Failure::new(codes::NO_ADDRESS, "missing")), Problem::NotConfigured { detail: String::new() });
    assert_eq!(problem_of(&Failure::new(codes::NO_MODEL, "missing")), Problem::NotConfigured { detail: String::new() });
    assert_eq!(
        problem_of(&Failure::new(codes::KEY_REJECTED, "bad key")),
        Problem::NotConfigured { detail: "bad key".into() }
    );
    assert_eq!(problem_of(&Failure::new(codes::TOO_LONG, "too long")), Problem::TooLongTranslate);
    assert_eq!(problem_of(&Failure::new(Failure::NOT_READY, "off")), Problem::AiOff);
    assert_eq!(problem_of(&Failure::new(codes::ASK_CUT_OFF, "cut")), Problem::CutOff);
    assert_eq!(problem_of(&Failure::new(codes::INTERRUPTED, "eof")), Problem::CutOff);
    assert_eq!(problem_of(&Failure::new(Failure::TIMEOUT, "slow")), Problem::Timeout);
    assert_eq!(problem_of(&Failure::new(codes::NET_TIMEOUT, "slow")), Problem::Timeout);
    assert_eq!(
        problem_of(&Failure::new(codes::SERVICE_DOWN, "503")),
        Problem::Failed { message: "503".into() }
    );
}
