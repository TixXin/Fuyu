use app_system_base::{
    Code,
    blob::Blobs,
    contract::Caller,
    oneshot::wait,
    place::{DataDir, Places},
    test_dir::TestDir,
    trace::silent,
};
use fuyu_system_sound::media_session::{MediaSession, Press, Seek, SetRepeat, SetShuffle, Target};

use super::{super::*, fake::*};

fn code(result: Result<()>) -> Option<Code> {
    result.err().map(|error| error.code)
}

#[test]
fn a_question_without_a_listener_is_answered_and_the_thread_ends_soon() {
    let fake = Fake::with(vec![player(1, "a.exe", "one")]);
    let media = media(&fake);
    let asked = media.sessions().expect("answered");
    assert!(asked.known);
    assert_eq!(asked.sessions[0].id, "a.exe");
    media.act("a.exe", Act::PlayPause).expect("done");
    until("the thread ends", || !media.is_working());
    assert!(fake.state().hear.is_none());
    fake.state().broken = true;
    assert!(!media.sessions().expect("answered").known);
    let failed = code(media.act("a.exe", Act::Next));
    assert_eq!(failed, Some(Code::Unreachable));
}

#[test]
fn only_the_named_player_is_controlled() {
    let fake = Fake::with(vec![player(1, "a.exe", "one"), player(2, "a.exe", "two")]);
    let media = media(&fake);
    media.act("a.exe#2", Act::Next).expect("done");
    assert_eq!(fake.state().done, [(2, Act::Next)]);
    fake.state().players.remove(1);
    let gone = code(media.act("a.exe#2", Act::Next));
    assert_eq!(gone, Some(Code::NotFound));
    assert_eq!(code(media.act("", Act::Next)), Some(Code::NotFound));
    assert_eq!(
        media.picture("b").map_err(|error| error.code),
        Err(Code::NotFound)
    );
    assert_eq!(fake.state().done.len(), 1);
}

#[test]
fn a_button_the_player_does_not_take_is_refused() {
    let mut one = player(1, "a.exe", "one");
    one.playing.can = Can {
        next: true,
        ..Can::default()
    };
    one.accepts = false;
    let fake = Fake::with(vec![one]);
    let media = media(&fake);
    for act in [
        Act::PlayPause,
        Act::Previous,
        Act::Seek(5),
        Act::Shuffle(true),
        Act::Repeat(Repeat::One),
    ] {
        assert_eq!(code(media.act("a.exe", act)), Some(Code::Unsupported));
    }
    assert!(fake.state().done.is_empty());
    assert_eq!(code(media.act("a.exe", Act::Next)), Some(Code::Unsupported));
    assert_eq!(fake.state().done.len(), 1);
}

#[test]
fn a_jump_stays_within_the_song() {
    let mut one = player(1, "a.exe", "one");
    one.playing.timeline = Some(Reported {
        position_ms: 0,
        duration_ms: 1_000,
        at_ms: None,
    });
    let fake = Fake::with(vec![one]);
    media(&fake).act("a.exe", Act::Seek(9_000)).expect("done");
    assert_eq!(fake.state().done, [(1, Act::Seek(1_000))]);
}

#[test]
fn the_service_passes_every_button_on_and_lends_the_cover_to_the_caller() {
    let dir = TestDir::new("media-calls");
    let root = dir.path().to_path_buf();
    let data_dir: DataDir = Arc::new(move |plugin: &str| root.join(plugin));
    let blobs = Blobs::new(dir.path().join("blobs"), Places::new(data_dir, silent()));
    let mut one = player(1, "a.exe", "one");
    one.picture = Some(vec![7; 10]);
    let fake = Fake::with(vec![one]);
    let service = MediaService::new(Arc::new(media(&fake)), blobs.clone());
    let caller = Caller::default;
    let id = || "a.exe".to_owned();
    wait(service.play_pause(caller(), Target { id: id() })).expect("done");
    wait(service.previous(caller(), Target { id: id() })).expect("done");
    let seek = Seek {
        id: id(),
        position_ms: 7,
    };
    wait(service.seek(caller(), seek)).expect("done");
    wait(service.shuffle(caller(), SetShuffle { id: id(), on: true })).expect("done");
    let repeat = SetRepeat {
        id: id(),
        repeat: Repeat::All,
    };
    wait(service.repeat(caller(), repeat)).expect("done");
    let done: Vec<Act> = fake.state().done.iter().map(|(_, act)| *act).collect();
    assert_eq!(
        done,
        [
            Act::PlayPause,
            Act::Previous,
            Act::Seek(7),
            Act::Shuffle(true),
            Act::Repeat(Repeat::All)
        ]
    );
    wait(service.press(caller(), Press { key: Key::Next })).expect("pressed");
    assert_eq!(fake.state().pressed, [Key::Next]);
    let artwork = || wait(service.artwork(caller(), Target { id: id() })).expect("asked");
    let cover = artwork().expect("a cover");
    assert_eq!(cover.size, 10);
    assert_eq!(blobs.size("", cover.blob), Ok(10));
    assert!(blobs.size("@a/other", cover.blob).is_err());
    fake.state().players[0].picture = Some(vec![0; MAX_ARTWORK as usize + 1]);
    assert_eq!(artwork(), None);
    fake.state().players[0].picture = None;
    assert_eq!(artwork(), None);
}
