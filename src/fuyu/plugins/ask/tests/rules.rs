use ask::capture::{
    MAX_CONSENTS, MAX_IMAGE_SIDE, MAX_SCREENSHOT_TEXT, MAX_SHOT_CHARS, MAX_SHOT_QUESTION,
    ShotSource, consent_key, fit_within, host_of, needs_image_consent, question_for,
    remember_consent, screenshot_messages, screenshot_text_of, system_prompt,
};
use ask::conversation::{
    AskFailure, MAX_QUEUED, MAX_QUESTION, MAX_SENT_CHARS, MAX_SENT_MESSAGES, Turn, TurnState,
    enqueue, is_too_long, messages_for, note_from, question_of, remove_queued, shift_queued,
    todo_from, truncate_for_edit, update_queued, with_passage, with_spoken,
};
use ask::grapheme::{char_count, cut_whole};
use ask::intake::looks_like_secret;
use fuyu_contracts_ai::ai::{MAX_CHARS, MAX_MESSAGES, Role};
use fuyu_contracts_ai::codes;
use fuyu_plugin::Failure;
use fuyu_system_image::ocr::{Line, Paragraph, Recognized};

fn done_turn(id: u64, question: &str, answer: &str) -> Turn {
    Turn {
        id,
        question: question.to_owned(),
        answer: answer.to_owned(),
        state: TurnState::Done,
        failure: None,
        copied: false,
    }
}

#[test]
fn follow_up_sends_earlier_done_turns_without_failed_or_blank_ones() {
    let turns = vec![
        done_turn(1, "什么是 RAG", "检索增强生成"),
        Turn {
            id: 2,
            question: "坏掉的".to_owned(),
            answer: "半截".to_owned(),
            state: TurnState::Failed,
            failure: Some(AskFailure::AiOff),
            copied: false,
        },
        done_turn(3, "举个例子", "   "),
        done_turn(4, "再短点", "查资料再回答"),
    ];
    let (messages, trimmed) = messages_for(&turns, "英文怎么说");
    assert!(!trimmed);
    let pairs: Vec<(Role, &str)> = messages
        .iter()
        .map(|msg| (msg.role, msg.text.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            (Role::User, "什么是 RAG"),
            (Role::Assistant, "检索增强生成"),
            (Role::User, "再短点"),
            (Role::Assistant, "查资料再回答"),
            (Role::User, "英文怎么说"),
        ]
    );
}

#[test]
fn long_chat_drops_oldest_turns_within_contract_limits() {
    const {
        assert!(MAX_SENT_MESSAGES < MAX_MESSAGES);
        assert!(MAX_SENT_CHARS <= MAX_CHARS);
    }
    let many: Vec<Turn> = (0..30)
        .map(|idx| done_turn(idx, &format!("q{idx}"), &format!("a{idx}")))
        .collect();
    let (by_turns, trimmed) = messages_for(&many, "last");
    assert!(trimmed);
    assert!(by_turns.len() <= MAX_SENT_MESSAGES + 1);
    assert_eq!(by_turns[0].role, Role::User);
    assert_eq!(by_turns[by_turns.len() - 3].text, "q29");

    let big = "字".repeat(6_000);
    let turns = vec![
        done_turn(1, "first", &big),
        done_turn(2, "second", &big),
        done_turn(3, "third", &big),
    ];
    let (by_chars, cut) = messages_for(&turns, "now");
    let total: usize = by_chars.iter().map(|msg| char_count(&msg.text)).sum();
    assert!(cut);
    assert!(total <= MAX_SENT_CHARS);
    assert_eq!(by_chars[0].text, "second");
    assert_eq!(by_chars.last().unwrap().text, "now");
}

#[test]
fn question_trimming_spoken_join_and_queue_operations_work() {
    assert_eq!(question_of("  hi \n"), "hi");
    assert_eq!(question_of("   "), "");
    assert!(!is_too_long(&"x".repeat(MAX_QUESTION), MAX_QUESTION));
    assert!(!is_too_long(&format!(" {} ", "x".repeat(MAX_QUESTION)), MAX_QUESTION));
    assert!(is_too_long(&"x".repeat(MAX_QUESTION + 1), MAX_QUESTION));

    assert_eq!(with_spoken("", "明天"), "明天");
    assert_eq!(with_spoken("翻译：", "明天"), "翻译：明天");
    assert_eq!(with_spoken("Translate ", "tomorrow"), "Translate tomorrow");

    let mut queue = Vec::new();
    assert!(!enqueue(&mut queue, "   ", 1));
    for idx in 1..=MAX_QUEUED as u64 {
        assert!(enqueue(&mut queue, &format!(" 追问 {idx} "), idx));
    }
    assert_eq!(queue.len(), MAX_QUEUED);
    assert!(!enqueue(&mut queue, "超出上限", 99));

    update_queued(&mut queue, 2, " 修改后的追问 2 ");
    assert_eq!(
        queue.iter().find(|item| item.id == 2).unwrap().text,
        "修改后的追问 2"
    );
    update_queued(&mut queue, 3, "   ");
    assert!(!queue.iter().any(|item| item.id == 3));

    assert_eq!(remove_queued(&mut queue, 4).unwrap().id, 4);
    assert!(shift_queued(&mut queue, Some(1)).is_none());
    let first = shift_queued(&mut queue, Some(2)).unwrap();
    assert_eq!(first.text, "追问 1");

    let turns = vec![
        done_turn(10, "第一问", "第一答"),
        done_turn(11, "第二问", "第二答"),
        done_turn(12, "第三问", "第三答"),
    ];
    let kept: Vec<u64> = truncate_for_edit(&turns, 11).into_iter().map(|t| t.id).collect();
    assert_eq!(kept, [10]);
    assert!(truncate_for_edit(&turns, 10).is_empty());
}

#[test]
fn passage_cuts_cleanly_at_grapheme_clusters_including_zwj_flags_and_accents() {
    assert_eq!(with_passage("总结一下", ""), ("总结一下".to_owned(), 0));
    let passage = "长".repeat(MAX_QUESTION + 500);
    let (alone, taken) = with_passage("", &passage);
    assert_eq!(char_count(&alone), MAX_QUESTION);
    assert_eq!(taken, MAX_QUESTION);

    let (asked, taken_with_q) = with_passage(" 总结一下 ", &passage);
    assert!(asked.starts_with("总结一下\n\n长"));
    assert_eq!(char_count(&asked), MAX_QUESTION);
    assert_eq!(taken_with_q, MAX_QUESTION - char_count("总结一下\n\n"));
    assert!(!is_too_long(&asked, MAX_QUESTION));

    for cluster in ["👨‍👩‍👧", "🇨🇳", "e\u{0301}", "👍🏽"] {
        let len = char_count(cluster);
        assert!(len >= 2);
        let too_tight = "a".repeat(MAX_QUESTION - len + 1);
        let (cut_out, _) = with_passage("", &format!("{too_tight}{cluster}b"));
        assert_eq!(cut_out, too_tight, "{cluster} must be left out whole");

        let exact_fit = "a".repeat(MAX_QUESTION - len);
        let (kept_whole, _) = with_passage("", &format!("{exact_fit}{cluster}b"));
        assert_eq!(
            kept_whole,
            format!("{exact_fit}{cluster}"),
            "{cluster} must be kept whole when it fits"
        );
    }

    let flags = "🇨🇳".repeat(20);
    let prefix = "a".repeat(MAX_QUESTION - 35);
    let (cut_flags, _) = with_passage("", &format!("{prefix}{flags}"));
    assert_eq!(cut_flags, format!("{prefix}{}", "🇨🇳".repeat(17)));

    assert_eq!(cut_whole("abc\r\ndef", 4), "abc");
    assert_eq!(cut_whole("abc\r\ndef", 5), "abc\r\n");

    let over = "问".repeat(MAX_QUESTION + 1);
    let (over_q, over_taken) = with_passage(&over, &passage);
    assert_eq!(over_taken, 0);
    assert!(is_too_long(&over_q, MAX_QUESTION));
}

#[test]
fn failure_classification_and_todo_note_extraction_follow_contracts() {
    assert_eq!(
        AskFailure::of(&Failure::new(codes::NO_KEY, "")),
        AskFailure::NotConfigured
    );
    assert_eq!(
        AskFailure::of(&Failure::new(codes::NO_MODEL, "missing model")),
        AskFailure::NotConfigured
    );
    assert_eq!(
        AskFailure::of(&Failure::new(codes::KEY_REJECTED, "密钥被拒")),
        AskFailure::Setup("密钥被拒".to_owned())
    );
    assert_eq!(
        AskFailure::of(&Failure::new(Failure::NOT_READY, "off")),
        AskFailure::AiOff
    );
    assert_eq!(
        AskFailure::of(&Failure::new(codes::RATE_LIMITED, "429")),
        AskFailure::Failed("429".to_owned())
    );

    assert_eq!(todo_from("买牛奶"), Some(("买牛奶".to_owned(), None)));
    assert_eq!(
        todo_from("## **准备周会**\n- 收集进度\n- 订会议室"),
        Some((
            "准备周会".to_owned(),
            Some("## **准备周会**\n- 收集进度\n- 订会议室".to_owned())
        ))
    );
    assert_eq!(
        todo_from("1. `cargo test` 先跑\n2. 再提交").unwrap().0,
        "cargo test 先跑"
    );
    let (long_title, long_note) = todo_from(&"长".repeat(300)).unwrap();
    assert_eq!(char_count(&long_title), 120);
    assert!(long_title.ends_with('…'));
    assert_eq!(char_count(&long_note.unwrap()), 300);
    assert_eq!(
        char_count(&todo_from(&"x\n".repeat(800)).unwrap().1.unwrap()),
        1_000
    );
    assert_eq!(todo_from("  \n "), None);
    assert_eq!(note_from(" 问 ", " 答 \n"), "问\n答");
}

#[test]
fn screenshot_rules_scale_consent_and_keep_picture_across_long_conversations() {
    assert_eq!(fit_within(800, 600, MAX_IMAGE_SIDE), (800, 600));
    assert_eq!(fit_within(3200, 1000, MAX_IMAGE_SIDE), (1600, 500));
    assert_eq!(fit_within(1000, 4000, MAX_IMAGE_SIDE), (400, 1600));
    assert_eq!(fit_within(9000, 2, MAX_IMAGE_SIDE), (1600, 1));

    assert_eq!(host_of("https://API.Example.com/v1"), "api.example.com");
    assert_eq!(consent_key("openai", "https://ignored.example"), "openai");
    assert_eq!(
        consent_key("custom", "https://API.Example.com/v1"),
        "custom:api.example.com"
    );
    assert_eq!(consent_key("custom", ""), "custom");

    let mut consented = Vec::new();
    assert!(needs_image_consent(true, false, "openai", &consented));
    assert!(!needs_image_consent(true, true, "custom:localhost:11434", &consented));
    assert!(!needs_image_consent(false, false, "openai", &consented));
    remember_consent(&mut consented, "openai");
    remember_consent(&mut consented, "openai");
    assert_eq!(consented, ["openai"]);
    assert!(!needs_image_consent(true, false, "openai", &consented));
    assert!(needs_image_consent(true, false, "deepseek", &consented));
    for idx in 0..40 {
        remember_consent(&mut consented, &format!("svc-{idx}"));
    }
    assert_eq!(consented.len(), MAX_CONSENTS);
    assert_eq!(consented.last().unwrap(), "svc-39");

    let img = ShotSource::Image { blob: 7 };
    let txt = ShotSource::Text {
        text: "Retry later".to_owned(),
        chars: 11,
    };
    assert!(system_prompt(&img).contains("picture in the first message"));
    assert!(system_prompt(&txt).contains("cannot see the picture"));

    let many: Vec<Turn> = (0..20)
        .map(|idx| done_turn(idx, &format!("q{idx}"), &format!("a{idx}")))
        .collect();
    let (trimmed, was_cut) = screenshot_messages(&img, &many, "last");
    assert!(was_cut);
    assert_eq!(trimmed.len(), 2 + 7 * 2 + 1);
    assert_eq!(trimmed[0].pictures.len(), 1);
    assert_eq!(trimmed[0].text, "q0");
    assert_eq!(trimmed[2].text, "q13");

    let big_txt = ShotSource::Text {
        text: "字".repeat(MAX_SCREENSHOT_TEXT),
        chars: MAX_SCREENSHOT_TEXT,
    };
    let big_turns: Vec<Turn> = (0..7)
        .map(|idx| done_turn(idx, &format!("q{idx}"), &"答".repeat(2_500)))
        .collect();
    const {
        assert!(MAX_SHOT_CHARS <= MAX_CHARS);
    }
    let (bounded, _) = screenshot_messages(&big_txt, &big_turns, &"问".repeat(MAX_SHOT_QUESTION));
    let total_chars: usize = bounded.iter().map(|msg| char_count(&msg.text)).sum();
    assert!(total_chars <= MAX_SHOT_CHARS);
    assert!(bounded[0].text.contains(&"字".repeat(100)) && bounded[0].text.ends_with("q0"));

    let huge_first = vec![
        done_turn(0, "q0", &"答".repeat(15_000)),
        done_turn(1, "q1", &"答".repeat(200)),
    ];
    let (shifted, _) = screenshot_messages(&big_txt, &huge_first, "last");
    assert_eq!(shifted.len(), 3);
    assert!(shifted[0].text.ends_with("q1"));

    assert_eq!(question_for("  ", "这是什么？"), "这是什么？");
    assert_eq!(question_for(" 为什么 ", "这是什么？"), "为什么");
    assert_eq!(
        char_count(&question_for(&"长".repeat(MAX_SHOT_QUESTION + 9), "")),
        MAX_SHOT_QUESTION
    );

    let recognized = Recognized {
        text: String::new(),
        paragraphs: vec![Paragraph {
            lines: vec![
                Line {
                    text: " Retry later ".to_owned(),
                    ..Line::default()
                },
                Line {
                    text: "错误代码".to_owned(),
                    ..Line::default()
                },
            ],
            ..Paragraph::default()
        }],
        latin_missing: false,
    };
    assert_eq!(screenshot_text_of(&recognized), "Retry later\n错误代码");

    assert!(looks_like_secret("sk-1234567890abcdefghijklmnop"));
    assert!(looks_like_secret("Abcdefghijklmnop1234567890ABCDEF"));
    assert!(!looks_like_secret("普通的一句话 what is RAG"));
}
