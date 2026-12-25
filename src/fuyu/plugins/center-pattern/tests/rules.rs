use center_pattern::config::{
    Choice, Config, Pattern, SIZE_DEFAULT, agent_icon_mark_extra_width, center_height,
    center_width, clamp_size, clamp_size_u32,
};
use center_pattern::mood::{
    AgentActivity, AgentPhase, CenterMood, DONE_HOLD_MS, ExtendedMood, MoodSignal,
    PRIORITY_FOCUS, PRIORITY_MUSIC, PRIORITY_PLUGIN_DEFAULT, PRIORITY_PLUGIN_MAX, PetMood,
    SignalKind, activities_from_sessions, agent_signal, arbitrate, doze_hour, effective_priority,
    local_hour, next_change_ms, next_doze_change_utc,
};
use center_pattern::old::{
    parse_center_pattern_config, parse_disabled_plugins, parse_night_doze,
};
use center_pattern::pets::{
    ChoiceLabels, PetChoicesState, PetEntry, PetOption, PetSource, build_pet_options,
    extract_display_name, is_safe_relative, is_valid_asset_id, is_valid_id, is_valid_sheet_name,
    parse_manifest, plugin_pet_id,
};
use center_pattern::sheet::{
    ImageFormat, ImageHeader, frame_rect, parse_header, pet_row, sheet_rows, sprite_layout,
};
use fuyu_contracts_agents::{Session, Status};
use fuyu_system_image::Rect;
use serde_json::json;

fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn webp_vp8x(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"RIFF\x00\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x10\x00\x00\x00".to_vec();
    bytes.extend(&(width - 1).to_le_bytes()[..3]);
    bytes.extend(&(height - 1).to_le_bytes()[..3]);
    bytes
}

fn webp_vp8l(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"RIFF\x00\x00\x00\x00WEBPVP8L\x00\x00\x00\x00\x2f".to_vec();
    bytes.extend(((width - 1) | ((height - 1) << 14) | (1 << 28)).to_le_bytes());
    bytes.extend([0; 5]);
    bytes
}

#[test]
fn pattern_size_and_choices_match_spec() {
    assert_eq!(clamp_size(24.0), 24);
    assert_eq!(clamp_size(18.0), 18);
    assert_eq!(clamp_size(21.6), 22);
    assert_eq!(clamp_size(4.0), 16);
    assert_eq!(clamp_size(99.0), 30);
    assert_eq!(clamp_size(f64::NAN), SIZE_DEFAULT);
    assert_eq!(clamp_size(f64::INFINITY), SIZE_DEFAULT);
    assert_eq!(clamp_size_u32(0), SIZE_DEFAULT);
    assert_eq!(clamp_size_u32(12), 16);
    assert_eq!(clamp_size_u32(40), 30);

    assert_eq!(Pattern::parse("cat"), Pattern::Cat);
    assert_eq!(Pattern::parse("mark"), Pattern::Mark);
    assert_eq!(Pattern::parse("dragon"), Pattern::Eyes);
    assert_eq!(Pattern::try_parse("dragon"), None);

    let default_pet = Config {
        pattern: Pattern::Pet,
        ..Config::default()
    };
    assert_eq!(default_pet.choice(), Choice::Pet("xiaoba".to_owned()));

    let trimmed_pet = Config {
        pattern: Pattern::Pet,
        pet: " noir ".to_owned(),
        ..Config::default()
    };
    assert_eq!(trimmed_pet.choice(), Choice::Pet("noir".to_owned()));

    let empty_pet = Config {
        pattern: Pattern::Pet,
        pet: "   ".to_owned(),
        ..Config::default()
    };
    assert_eq!(empty_pet.choice(), Choice::Builtin(Pattern::Eyes));

    assert_eq!(center_height(Pattern::Eyes, 24), 24);
    assert_eq!(center_height(Pattern::Pet, 24), 28);
    assert_eq!(center_width(Pattern::Eyes, 24), 48);
    assert_eq!(center_width(Pattern::Pet, 24), 30);
    assert_eq!(center_width(Pattern::Mark, 24), 35);
    assert_eq!(agent_icon_mark_extra_width(24), 17);
}

#[test]
fn image_headers_grid_rows_and_sprite_geometry() {
    let header = |format, width, height| Some(ImageHeader { format, width, height });
    assert_eq!(parse_header(&png_header(1536, 1872)), header(ImageFormat::Png, 1536, 1872));
    assert_eq!(parse_header(&webp_vp8x(1536, 2288)), header(ImageFormat::Webp, 1536, 2288));
    assert_eq!(parse_header(&webp_vp8l(1536, 1872)), header(ImageFormat::Webp, 1536, 1872));
    let mut lossy = b"RIFF\x00\x00\x00\x00WEBPVP8 \x00\x00\x00\x00\x00\x00\x00\x9d\x01\x2a".to_vec();
    lossy.extend([0x00, 0x06, 0x50, 0x07]);
    assert_eq!(parse_header(&lossy), header(ImageFormat::Webp, 1536, 1872));
    assert_eq!(parse_header(b"RIFF\x10\x00\x00\x00AVI LIST"), None);
    assert_eq!(parse_header(b"GIF89a"), None);
    assert_eq!(parse_header(b"<svg></svg>"), None);
    assert_eq!(parse_header(&png_header(1536, 1872)[..20]), None);
    assert_eq!(ImageFormat::Png.mime(), "image/png");
    assert_eq!(ImageFormat::Webp.mime(), "image/webp");

    assert_eq!(sheet_rows(1536, 1872), Some(9));
    assert_eq!(sheet_rows(1536, 2288), Some(11));
    assert_eq!(sheet_rows(768, 936), Some(9));
    assert_eq!(sheet_rows(3072, 3744), Some(9));
    assert_eq!(sheet_rows(6144, 7488), None);
    assert_eq!(sheet_rows(1536, 1536), None);
    assert_eq!(sheet_rows(0, 0), None);

    assert_eq!(pet_row(PetMood::Idle).row, 0);
    assert_eq!(pet_row(PetMood::Idle).frames, 6);
    assert_eq!(pet_row(PetMood::Idle).duration_ms, 1100);
    assert_eq!(pet_row(PetMood::Running).row, 7);
    assert_eq!(pet_row(PetMood::Waiting).row, 6);
    assert_eq!(pet_row(PetMood::Failed).row, 5);
    assert_eq!(pet_row(PetMood::Failed).frames, 8);
    assert_eq!(pet_row(PetMood::Done).row, 3);

    let idle_layout = sprite_layout(PetMood::Idle, 9);
    assert_eq!(idle_layout.row_shift_pct, 0.0);
    assert_eq!(idle_layout.loop_shift_pct, -75.0);
    let running_layout = sprite_layout(PetMood::Running, 9);
    assert!((running_layout.row_shift_pct - (-700.0 / 9.0)).abs() < 1e-9);
    assert_eq!(sprite_layout(PetMood::Failed, 11).loop_shift_pct, -100.0);

    assert_eq!(
        frame_rect(1536, 1872, 9, PetMood::Waiting, 0),
        Some(Rect { x: 0, y: 6 * 208, width: 192, height: 208 })
    );
    assert_eq!(
        frame_rect(1536, 1872, 9, PetMood::Done, 5),
        Some(Rect { x: 192, y: 3 * 208, width: 192, height: 208 })
    );
    assert_eq!(frame_rect(1536, 1872, 0, PetMood::Idle, 0), None);
}

#[test]
fn mood_priority_hierarchy_and_mappings() {
    let now = 100_000;
    let act = |phase, ago| AgentActivity {
        phase,
        updated_at: now - ago,
        compacting: false,
    };
    let compact = |phase| AgentActivity {
        phase,
        updated_at: now,
        compacting: true,
    };

    let mood_of = |agents: &[AgentActivity]| {
        let signals: Vec<_> = agent_signal(agents, now).into_iter().collect();
        arbitrate(&signals, now, 0, false).to_center()
    };

    assert_eq!(mood_of(&[]), CenterMood::Idle);
    assert_eq!(mood_of(&[act(AgentPhase::Running, 0), act(AgentPhase::Waiting, 0)]), CenterMood::Waiting);
    assert_eq!(mood_of(&[act(AgentPhase::Failed, 0), act(AgentPhase::Running, 0)]), CenterMood::Running);
    assert_eq!(mood_of(&[compact(AgentPhase::Running), act(AgentPhase::Running, 0)]), CenterMood::Running);
    assert_eq!(mood_of(&[compact(AgentPhase::Running), act(AgentPhase::Failed, 0)]), CenterMood::Compacting);
    assert_eq!(mood_of(&[act(AgentPhase::Stale, 0), act(AgentPhase::Failed, 0)]), CenterMood::Failed);
    assert_eq!(mood_of(&[act(AgentPhase::Stale, 0), act(AgentPhase::Completed, 1000)]), CenterMood::Stale);
    assert_eq!(mood_of(&[act(AgentPhase::Completed, 1000)]), CenterMood::Done);
    assert_eq!(mood_of(&[act(AgentPhase::Completed, DONE_HOLD_MS)]), CenterMood::Idle);

    assert_eq!(ExtendedMood::Playing.to_center(), CenterMood::Running);
    assert_eq!(ExtendedMood::Focus.to_center(), CenterMood::Running);
    assert_eq!(CenterMood::Compacting.to_pet(), PetMood::Running);
    assert_eq!(CenterMood::Stale.to_pet(), PetMood::Failed);
    assert_eq!(CenterMood::Sleep.to_pet(), PetMood::Idle);
    assert_eq!(CenterMood::Waiting.to_pet(), PetMood::Waiting);
    assert_eq!(CenterMood::Done.to_pet(), PetMood::Done);

    let plugin_high = MoodSignal {
        id: "p1".into(),
        source: "ext".into(),
        kind: SignalKind::Plugin,
        mood: ExtendedMood::Waiting,
        priority: Some(999),
        updated_at: now,
        expires_at: None,
    };
    assert_eq!(effective_priority(&plugin_high), PRIORITY_PLUGIN_MAX);

    let plugin_default = MoodSignal {
        id: "p2".into(),
        source: "ext".into(),
        kind: SignalKind::Plugin,
        mood: ExtendedMood::Done,
        priority: None,
        updated_at: now,
        expires_at: None,
    };
    assert_eq!(effective_priority(&plugin_default), PRIORITY_PLUGIN_DEFAULT);

    let music = MoodSignal {
        id: "music".into(),
        source: "music".into(),
        kind: SignalKind::Music,
        mood: ExtendedMood::Playing,
        priority: Some(PRIORITY_MUSIC),
        updated_at: now,
        expires_at: None,
    };
    let focus = MoodSignal {
        id: "timer".into(),
        source: "timer".into(),
        kind: SignalKind::Focus,
        mood: ExtendedMood::Focus,
        priority: Some(PRIORITY_FOCUS),
        updated_at: now,
        expires_at: None,
    };
    assert_eq!(arbitrate(&[plugin_high.clone(), music.clone()], now, 0, false), ExtendedMood::Playing);
    assert_eq!(arbitrate(&[music.clone(), focus.clone()], now, 0, false), ExtendedMood::Focus);

    let expired_focus = MoodSignal {
        expires_at: Some(now),
        ..focus
    };
    assert_eq!(arbitrate(&[expired_focus, music], now, 0, false), ExtendedMood::Playing);

    let older_plugin = MoodSignal {
        id: "old".into(),
        source: "a".into(),
        kind: SignalKind::Plugin,
        mood: ExtendedMood::Failed,
        priority: Some(35),
        updated_at: now - 10,
        expires_at: None,
    };
    let newer_plugin = MoodSignal {
        id: "new".into(),
        source: "b".into(),
        kind: SignalKind::Plugin,
        mood: ExtendedMood::Done,
        priority: Some(35),
        updated_at: now,
        expires_at: Some(now + 5_000),
    };
    assert_eq!(arbitrate(&[older_plugin, newer_plugin.clone()], now, 0, false), ExtendedMood::Done);
    assert_eq!(next_change_ms(&[], &[newer_plugin], now, 0, false), Some(now + 5_000));
}

#[test]
fn night_doze_hours_and_timezone_boundaries() {
    assert!(doze_hour(23));
    assert!(doze_hour(0));
    assert!(doze_hour(5));
    assert!(!doze_hour(6));
    assert!(!doze_hour(22));

    let hour_ms = 3_600_000_u64;
    let base_day = 1_800_000_000_000_u64 - (1_800_000_000_000_u64 % (24 * hour_ms));
    let utc_1530 = base_day + 15 * hour_ms + 30 * 60_000;
    assert_eq!(local_hour(utc_1530, 480), 23);
    assert_eq!(arbitrate(&[], utc_1530, 480, true), ExtendedMood::Sleep);
    assert_eq!(arbitrate(&[], utc_1530, 480, false), ExtendedMood::Idle);
    assert_eq!(arbitrate(&[], utc_1530, 0, true), ExtendedMood::Idle);

    let next_change = next_doze_change_utc(utc_1530, 480);
    assert_eq!(local_hour(next_change, 480), 6);
    assert_eq!(next_change - utc_1530, 6 * hour_ms + 30 * 60_000);

    let utc_0200 = base_day + 2 * hour_ms;
    assert_eq!(local_hour(utc_0200, -300), 21);
    let neg_next = next_doze_change_utc(utc_0200, -300);
    assert_eq!(local_hour(neg_next, -300), 23);
    assert_eq!(neg_next - utc_0200, 2 * hour_ms);

    let done_agents = [AgentActivity {
        phase: AgentPhase::Completed,
        updated_at: utc_1530 - 1_000,
        compacting: false,
    }];
    assert_eq!(next_change_ms(&done_agents, &[], utc_1530, 480, true), Some(utc_1530 + 2_000));
}

#[test]
fn sessions_mapping_skips_ended_and_maps_stale() {
    let sessions = vec![
        Session {
            id: "ended".into(),
            status: Status::Waiting,
            ended: true,
            updated_ms: 100,
            ..Session::default()
        },
        Session {
            id: "stale".into(),
            status: Status::Working,
            stale: true,
            updated_ms: 200,
            ..Session::default()
        },
        Session {
            id: "done".into(),
            status: Status::Done,
            updated_ms: 300,
            ..Session::default()
        },
    ];
    let acts = activities_from_sessions(&sessions);
    assert_eq!(acts.len(), 2);
    assert_eq!(acts[0].phase, AgentPhase::Stale);
    assert_eq!(acts[1].phase, AgentPhase::Completed);
}

#[test]
fn pet_validation_and_choice_list_rules() {
    for valid in ["dimo-stand", "hanli_aiesst", "v1.2", "xiaoba"] {
        assert!(is_valid_id(valid), "{valid}");
    }
    for invalid in ["", ".hidden", "../outside", "..\\outside", "a/b", "C:\\Windows", "a\0b"] {
        assert!(!is_valid_id(invalid), "{invalid}");
    }
    assert!(is_valid_asset_id("neko-1.2"));
    assert!(!is_valid_asset_id("Neko"));

    for valid in ["spritesheet.webp", "Sheet.PNG"] {
        assert!(is_valid_sheet_name(valid), "{valid}");
    }
    for invalid in ["../a.webp", "..\\a.webp", "C:a.webp", "sub/a.png", "a.svg", "a.webp.exe", ".."] {
        assert!(!is_valid_sheet_name(invalid), "{invalid}");
    }

    assert!(is_safe_relative("mascots/neko/pet.json"));
    assert!(!is_safe_relative("../outside/pet.json"));
    assert!(!is_safe_relative("/etc/passwd"));
    assert!(!is_safe_relative("C:/pet.json"));
    assert!(!is_safe_relative("a\\b.json"));

    assert_eq!(plugin_pet_id("@acme/pets", "neko"), "plugin.acme.pets.neko");
    assert_eq!(
        extract_display_name(&json!({ "zh-CN": "像素小猫", "en": "Pixel Neko" }), "zh-CN").as_deref(),
        Some("像素小猫")
    );
    assert_eq!(
        extract_display_name(&json!({ "zh-CN": "像素小猫", "en": "Pixel Neko" }), "en").as_deref(),
        Some("Pixel Neko")
    );

    let bom_manifest = parse_manifest("\u{feff}{\"displayName\":\"Marked\"}".as_bytes()).unwrap();
    assert_eq!(bom_manifest.display_name.as_deref(), Some("Marked"));

    let labels = ChoiceLabels {
        unset: "unset",
        none: "none",
        failed: "failed",
        loading: "loading",
        app: "app",
    };
    let pets = vec![
        PetEntry {
            id: "a".into(),
            display_name: "A".into(),
            source: PetSource::App,
            sheet_path: "pets/a/spritesheet.webp".into(),
            width: 1536,
            height: 1872,
            rows: 9,
        },
        PetEntry {
            id: "b".into(),
            display_name: "B".into(),
            source: PetSource::Codex,
            sheet_path: "codex/b/spritesheet.webp".into(),
            width: 1536,
            height: 1872,
            rows: 9,
        },
    ];
    let ready = build_pet_options(PetChoicesState::Ready(&pets), "b", &labels, |id| format!("{id}?"));
    assert_eq!(
        ready.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(),
        ["unset", "A · app", "B"]
    );
    let missing = build_pet_options(PetChoicesState::Ready(&pets), "gone", &labels, |id| format!("{id}?"));
    assert_eq!(missing.last(), Some(&PetOption { value: "gone".into(), label: "gone?".into() }));
    assert_eq!(
        build_pet_options(PetChoicesState::Ready(&[]), "", &labels, |id| format!("{id}?")),
        vec![PetOption { value: String::new(), label: "none".into() }]
    );
    assert_eq!(
        build_pet_options(PetChoicesState::Failed, "b", &labels, |id| format!("{id}?")),
        vec![
            PetOption { value: String::new(), label: "failed".into() },
            PetOption { value: "b".into(), label: "b".into() },
        ]
    );
    assert_eq!(
        build_pet_options(PetChoicesState::Loading, "b", &labels, |id| format!("{id}?")),
        vec![PetOption { value: "b".into(), label: "loading".into() }]
    );
}

#[test]
fn legacy_yaml_and_settings_parsing() {
    let yml = "\u{feff}- id: center-pattern\n  enabled: true\n  config:\n    pattern: pet\n    pet: \" noir \"\n    size: 40\n- id: \"@acme/pets\"\n  enabled: false\n";
    let cfg = parse_center_pattern_config(yml);
    assert_eq!(cfg.get("pattern"), Some(&json!("pet")));
    assert_eq!(cfg.get("pet"), Some(&json!("noir")));
    assert_eq!(cfg.get("size"), Some(&json!(30)));

    let disabled = parse_disabled_plugins(yml);
    assert!(disabled.contains("@acme/pets"));
    assert!(!disabled.contains("center-pattern"));

    assert_eq!(parse_night_doze("\u{feff}{\"jellyfishNightDoze\":true}"), Some(true));
    assert_eq!(parse_night_doze("{}"), None);
}
