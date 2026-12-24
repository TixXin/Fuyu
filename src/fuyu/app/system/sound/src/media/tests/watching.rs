use std::{sync::atomic::Ordering, thread, time::Instant};

use app_system_base::clock::wall_ms;

use super::{super::*, fake::*};

fn titles(sessions: &Sessions) -> Vec<&str> {
    sessions
        .sessions
        .iter()
        .map(|one| one.track.title.as_str())
        .collect()
}

#[test]
fn nothing_runs_until_someone_listens_and_it_stops_with_the_last_one() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    let media = media(&fake);
    assert!(!media.is_working());
    let (first, second) = (Ear::on(&media), Ear::on(&media));
    assert_eq!(titles(&first.wait(1)[0]), ["one"]);
    assert_eq!(first.wait(1), second.wait(1));
    assert_eq!(fake.state().opened.len(), 1);
    first.leave();
    thread::sleep(Duration::from_millis(100));
    assert!(media.is_working());
    fake.change(1, Signal::Song(1), |one| {
        one.song.track.title = "two".into()
    });
    assert_eq!(titles(&second.wait(2)[1]), ["two"]);
    second.leave();
    until("the thread ends", || !media.is_working());
    assert_eq!(fake.state().closed, 1);
    let again = Ear::on(&media);
    assert_eq!(titles(&again.wait(1)[0]), ["two"]);
}

#[test]
fn signals_that_come_together_are_told_once() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    let media = media(&fake);
    let ear = Ear::on(&media);
    ear.wait(1);
    fake.change(1, Signal::Song(1), |one| {
        one.song.track.title = "two".into()
    });
    fake.change(1, Signal::Playing(1), |one| {
        one.playing.playback = Playback::Paused
    });
    fake.tell(Signal::Sessions);
    let all = ear.quiet_at(2);
    assert_eq!(all[1].sessions[0].track.title, "two");
    assert_eq!(all[1].sessions[0].playback, Playback::Paused);
}

#[test]
fn the_clock_running_on_is_not_news_and_a_jump_is() {
    let started = wall_ms();
    let told = |position_ms: u64, at_ms: i64| {
        Some(Reported {
            position_ms,
            duration_ms: 300_000,
            at_ms: Some(at_ms),
        })
    };
    let mut one = player(1, "a.exe", "one");
    one.playing.timeline = told(5_000, started);
    let fake = Fake::with(vec![one]);
    let media = media(&fake);
    let ear = Ear::on(&media);
    ear.wait(1);
    for _ in 0..4 {
        let now = wall_ms();
        fake.change(1, Signal::Playing(1), |one| {
            one.playing.timeline = told(5_000 + (now - started) as u64, now);
        });
        thread::sleep(Duration::from_millis(40));
    }
    ear.quiet_at(1);
    let now = wall_ms();
    fake.change(1, Signal::Playing(1), |one| {
        one.playing.timeline = told(120_000, now);
    });
    let all = ear.quiet_at(2);
    let timeline = all[1].sessions[0].timeline.expect("a timeline");
    assert_eq!((timeline.position_ms, timeline.at_ms), (120_000, now));
}

#[test]
fn players_come_and_go_and_buttons_change() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    fake.state().current = Some(1);
    let media = media(&fake);
    let ear = Ear::on(&media);
    assert!(ear.wait(1)[0].sessions[0].current);
    fake.state().players.push(player(2, "a.exe", "two"));
    fake.state().players.push(player(3, "Fuyu.exe", "ding"));
    fake.state().current = Some(2);
    fake.tell(Signal::Sessions);
    let two = ear.wait(2)[1].clone();
    let ids: Vec<_> = two.sessions.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, ["a.exe", "a.exe#2"]);
    assert_eq!(two.sessions[1].app, "a.exe");
    assert!(!two.sessions[0].current && two.sessions[1].current);
    fake.change(2, Signal::Playing(2), |one| one.playing.can.next = false);
    assert!(!ear.wait(3)[2].sessions[1].can.next);
    fake.state().players.remove(0);
    fake.tell(Signal::Sessions);
    assert_eq!(ear.quiet_at(4)[3].sessions[0].id, "a.exe#2");
}

#[test]
fn a_lost_connection_is_unknown_and_not_empty_and_comes_back() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    let media = media(&fake);
    let ear = Ear::on(&media);
    ear.wait(1);
    fake.state().broken = true;
    fake.tell(Signal::Sessions);
    let lost = ear.wait(2)[1].clone();
    assert!(!lost.known && lost.sessions.is_empty());
    assert!(!media.sessions().expect("answered").known);
    until("three more tries", || fake.state().opened.len() >= 4);
    fake.state().broken = false;
    let back = ear.wait(3)[2].clone();
    assert!(back.known);
    assert_eq!(back.sessions[0].id, "a.exe");
    let opened = fake.state().opened.clone();
    let waits: Vec<Duration> = opened
        .windows(2)
        .skip(1)
        .map(|pair| pair[1].duration_since(pair[0]))
        .collect();
    assert!(waits[0] >= Duration::from_millis(80), "{waits:?}");
    assert!(waits[1] >= Duration::from_millis(160), "{waits:?}");
    fake.tell(Signal::Lost);
    let all = ear.wait(5);
    assert!(!all[3].known && all[4].known);
}

#[test]
fn a_crash_while_reading_counts_as_a_lost_connection() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    let media = media(&fake);
    let ear = Ear::on(&media);
    ear.wait(1);
    fake.state().crash = true;
    fake.tell(Signal::Sessions);
    let all = ear.wait(3);
    assert!(!all[1].known && all[2].known);
}

#[test]
fn a_missed_signal_is_made_up_for_by_the_regular_look() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    let pace = Pace {
        check: Duration::from_millis(40),
        ..quick()
    };
    let media = Media::with_pace(Arc::new(fake.clone()), pace);
    let ear = Ear::on(&media);
    ear.wait(1);
    fake.state().players.push(player(2, "b.exe", "two"));
    assert_eq!(titles(&ear.wait(2)[1]), ["one", "two"]);
    fake.state().players[0].song.track.title = "three".into();
    ear.quiet_at(2);
    fake.state().silent = true;
    assert_eq!(titles(&ear.wait(3)[2]), ["three", "two"]);
}

#[test]
fn another_cover_for_the_same_song_gets_another_version() {
    let mut one = player(1, "a.exe", "one");
    one.song.artwork = true;
    one.picture = Some(vec![1]);
    let fake = Fake::with(vec![one]);
    let media = media(&fake);
    let ear = Ear::on(&media);
    let version = |all: &[Sessions]| all.last().expect("a state").sessions[0].artwork_version;
    let first = version(&ear.wait(1));
    assert_ne!(first, 0);
    fake.change(1, Signal::Song(1), |one| one.picture = Some(vec![2]));
    let second = version(&ear.wait(2));
    assert_ne!(second, first);
    fake.tell(Signal::Song(1));
    ear.quiet_at(2);
    fake.change(1, Signal::Song(1), |one| one.picture = Some(vec![3]));
    assert!(![0, first, second].contains(&version(&ear.wait(3))));
    fake.change(1, Signal::Song(1), |one| one.song.artwork = false);
    assert_eq!(version(&ear.wait(4)), 0);
}

#[test]
fn a_hanging_player_is_left_behind_and_a_new_thread_takes_over() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    let pace = Pace {
        call: Duration::from_millis(200),
        ..quick()
    };
    let media = Media::with_pace(Arc::new(fake.clone()), pace);
    let ear = Ear::on(&media);
    ear.wait(1);
    fake.hang.store(true, Ordering::SeqCst);
    let asked = Instant::now();
    let failed = media.act("a.exe", Act::Next).expect_err("it hangs");
    assert_eq!(failed.code, app_system_base::Code::Timeout);
    assert!(asked.elapsed() < Duration::from_secs(3));
    assert!(!ear.wait(2)[1].known);
    let mut last = failed;
    for _ in 0..6 {
        last = media.act("a.exe", Act::Next).expect_err("it hangs");
    }
    assert_eq!(last.code, app_system_base::Code::Busy);
    assert!(fake.hung.load(Ordering::SeqCst) <= 4);
    fake.hang.store(false, Ordering::SeqCst);
    until("it is known again", || {
        ear.all().last().is_some_and(|last| last.known)
    });
    assert!(fake.state().done.is_empty());
    media.act("a.exe", Act::Next).expect("it answers again");
    assert_eq!(fake.state().done, [(1, Act::Next)]);
}
