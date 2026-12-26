use agent_notices::detect::{Looks, Phase};
use agent_notices::packs::{
    LEGACY_PACK_MANIFEST, PACK_MANIFEST, PackError, is_safe_relative, is_valid_pack_id,
    plan_sound_pack,
};
use agent_notices::sounds::{
    IDLE_SOUND_MS, IdleSessions, SoundEvent, SoundPrefs, changes, is_quiet_time, parse_clock, pick,
    reminder_sound, sound_for,
};
use fuyu_contracts_agents::{Session, Status};
use fuyu_system_sound::audio::chime;

fn session(id: &str, status: Status, detail: &str) -> Session {
    Session {
        id: id.to_owned(),
        agent: "claudeCode".to_owned(),
        title: id.to_owned(),
        status,
        detail: detail.to_owned(),
        updated_ms: 10_000,
        listed: true,
        unseen: true,
        ..Session::default()
    }
}

#[test]
fn state_changes_and_whole_turns_map_to_expected_sounds() {
    assert_eq!(
        sound_for(None, &session("a", Status::Working, "")),
        Some(SoundEvent::Start)
    );
    assert_eq!(sound_for(None, &session("a", Status::Done, "")), None);
    assert_eq!(
        sound_for(Some(Phase::Working), &session("a", Status::Done, "")),
        Some(SoundEvent::Complete)
    );
    assert_eq!(
        sound_for(Some(Phase::Working), &session("a", Status::Failed, "")),
        Some(SoundEvent::Error)
    );
    assert_eq!(
        sound_for(
            Some(Phase::Working),
            &session("a", Status::Waiting, "Bash ls")
        ),
        Some(SoundEvent::Approval)
    );
    assert_eq!(
        sound_for(
            Some(Phase::Working),
            &session("a", Status::Waiting, "AskUserQuestion pick?")
        ),
        Some(SoundEvent::Question)
    );
    assert_eq!(
        sound_for(
            Some(Phase::Working),
            &session("a", Status::Done, "Your turn\n↩")
        ),
        Some(SoundEvent::Question)
    );
    assert_eq!(
        sound_for(
            Some(Phase::Working),
            &session("a", Status::Done, "Background\n⋯")
        ),
        None
    );
    assert_eq!(
        sound_for(Some(Phase::Done), &session("a", Status::Working, "")),
        Some(SoundEvent::Ack)
    );
    assert_eq!(
        reminder_sound(&session("a", Status::Waiting, "AskUserQuestion q")),
        SoundEvent::Question
    );
    assert_eq!(
        reminder_sound(&session("a", Status::Done, "reply\n↩")),
        SoundEvent::Question
    );
    assert_eq!(
        reminder_sound(&session("a", Status::Waiting, "Bash test")),
        SoundEvent::Approval
    );

    let mut looks = Looks::default();
    assert!(changes(&looks, &[session("a", Status::Working, "")], 1_000).is_empty());
    let mut t1 = session("a", Status::Done, "first");
    t1.turn_ms = 1_000;
    t1.updated_ms = 2_000;
    looks.advance(&[t1], &[], 2_000);

    let mut t2 = session("a", Status::Done, "second");
    t2.turn_ms = 5_000;
    t2.updated_ms = 6_000;
    let found: Vec<SoundEvent> = changes(&looks, &[t2], 7_000)
        .into_iter()
        .map(|(e, _)| e)
        .collect();
    assert_eq!(found, [SoundEvent::Complete]);
}

#[test]
fn priority_picks_highest_and_quiet_when_in_front_spares_start_and_ack() {
    let s_done = session("done", Status::Done, "");
    let s_fail = session("fail", Status::Failed, "");
    let s_start = session("start", Status::Working, "");
    let s_ack = session("ack", Status::Working, "");
    let all = || {
        vec![
            (SoundEvent::Ack, &s_ack),
            (SoundEvent::Start, &s_start),
            (SoundEvent::Complete, &s_done),
            (SoundEvent::Error, &s_fail),
        ]
    };

    let prefs = SoundPrefs::default();
    assert_eq!(pick(all(), &prefs, 12 * 60, &[]), Some(SoundEvent::Error));
    assert_eq!(
        pick(
            all(),
            &SoundPrefs {
                enabled: false,
                ..prefs.clone()
            },
            12 * 60,
            &[]
        ),
        None
    );
    assert_eq!(
        pick(
            all(),
            &SoundPrefs {
                volume: 0,
                ..prefs.clone()
            },
            12 * 60,
            &[]
        ),
        None
    );

    let quiet_front = SoundPrefs {
        quiet_when_in_front: true,
        ..prefs
    };
    assert_eq!(
        pick(
            all(),
            &quiet_front,
            12 * 60,
            &["fail".to_owned(), "done".to_owned()]
        ),
        Some(SoundEvent::Start)
    );
    assert_eq!(
        pick(
            vec![(SoundEvent::Start, &s_start), (SoundEvent::Ack, &s_ack)],
            &quiet_front,
            12 * 60,
            &["start".to_owned(), "ack".to_owned()]
        ),
        Some(SoundEvent::Start)
    );
}

#[test]
fn quiet_hours_handle_same_day_cross_midnight_and_equal_bounds() {
    assert_eq!(parse_clock("09:30"), Some(570));
    assert_eq!(parse_clock("24:00"), None);
    assert!(is_quiet_time(23 * 60, "22:00", "08:00"));
    assert!(is_quiet_time(7 * 60 + 59, "22:00", "08:00"));
    assert!(!is_quiet_time(8 * 60, "22:00", "08:00"));
    assert!(is_quiet_time(13 * 60, "12:00", "14:00"));
    assert!(!is_quiet_time(14 * 60, "12:00", "14:00"));
    assert!(!is_quiet_time(8 * 60, "08:00", "08:00"));
}

#[test]
fn unseen_finished_session_plays_idle_sound_once_after_five_minutes() {
    let mut idle = IdleSessions::default();
    let done = [session("a", Status::Done, "finished")];
    assert!(idle.take_due(&done, |s| s.unseen, 1_000).is_empty());
    assert_eq!(idle.next_due_ms(), Some(1_000 + IDLE_SOUND_MS));
    assert!(idle
        .take_due(&done, |s| s.unseen, 1_000 + IDLE_SOUND_MS - 1)
        .is_empty());
    assert_eq!(
        idle.take_due(&done, |s| s.unseen, 1_000 + IDLE_SOUND_MS)
            .len(),
        1
    );
    assert_eq!(idle.next_due_ms(), None);
    assert!(idle
        .take_due(&done, |s| s.unseen, 1_000 + IDLE_SOUND_MS * 2)
        .is_empty());
    assert!(idle
        .take_due(&done, |_| false, 1_000 + IDLE_SOUND_MS * 3)
        .is_empty());
    assert!(idle.since.is_empty());
}

#[test]
fn builtin_chimes_cover_every_sound_event_and_match_audio_contract() {
    for event in SoundEvent::ALL {
        assert!(chime::ALL.contains(&event.chime()), "{}", event.name());
        assert_eq!(event.builtin_path(), format!("fuyu:{}", event.name()));
    }
}

#[test]
fn sound_pack_planner_prefers_fuyu_over_focusd_supports_cesp_and_filename_hints() {
    assert!(is_valid_pack_id("kalimba-190a"));
    assert!(!is_valid_pack_id("../bad"));
    assert!(is_safe_relative("sub/done.wav"));
    assert!(!is_safe_relative("../done.wav"));
    assert!(!is_safe_relative("C:/done.wav"));

    let paths = vec![
        "fuyu-done.wav".to_owned(),
        "old-done.wav".to_owned(),
        "approve.ogg".to_owned(),
        "task-error.mp3".to_owned(),
    ];
    let jsons = vec![
        (
            LEGACY_PACK_MANIFEST.to_owned(),
            r#"{"name":"Old Pack","sounds":{"complete":"old-done.wav"}}"#.to_owned(),
        ),
        (
            PACK_MANIFEST.to_owned(),
            r#"{"name":"New Pack","author":"Tixxin","license":"MIT","sounds":{"complete":"fuyu-done.wav","approval":"approve.ogg"}}"#.to_owned(),
        ),
    ];
    let plan = plan_sound_pack("folder", &paths, &jsons).expect("valid pack");
    assert_eq!(plan.name, "New Pack");
    assert_eq!(plan.author, "Tixxin");
    assert_eq!(
        plan.sounds.get(&SoundEvent::Complete).map(String::as_str),
        Some("fuyu-done.wav")
    );
    assert_eq!(
        plan.sounds.get(&SoundEvent::Approval).map(String::as_str),
        Some("approve.ogg")
    );
    assert_eq!(
        plan.sounds.get(&SoundEvent::Question).map(String::as_str),
        Some("approve.ogg")
    );
    assert_eq!(
        plan.sounds.get(&SoundEvent::Error).map(String::as_str),
        Some("task-error.mp3")
    );

    let cesp_paths = vec!["chime.flac".to_owned()];
    let cesp_jsons = vec![(
        "openpeon.json".to_owned(),
        r#"{"sounds":[{"cesp_category":"session.start","file":"chime.flac"}]}"#.to_owned(),
    )];
    let cesp = plan_sound_pack("peon", &cesp_paths, &cesp_jsons).expect("cesp");
    assert_eq!(
        cesp.sounds.get(&SoundEvent::Start).map(String::as_str),
        Some("chime.flac")
    );

    assert_eq!(
        plan_sound_pack("empty", &["readme.txt".to_owned()], &[]),
        Err(PackError::NoSounds)
    );
}
