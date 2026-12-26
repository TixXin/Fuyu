mod common;

use common::{World, act, page, session, untimed};
use fuyu_plugin::fake::{Fake, LOCALES};
use fuyu_plugin::view::IconSource;
use fuyu_plugin::{Point, Surface};
use fuyu_system_sound::media_session::Session;
use music::widget::WIDGET;
use music::{Act, Music};

fn widget() -> Surface {
    Surface::new(Point::Widget, WIDGET)
}

fn songs(locale: &str) -> Vec<Session> {
    let (title, artist, album) = if locale.starts_with("zh") { ("雨伞", "纸船乐队", "雨天集") } else { ("Umbrella", "Paper Boats", "Rainy days") };
    let mut playing = session("Spotify.exe", title, true);
    (playing.track.artist, playing.track.album) = (artist.to_owned(), album.to_owned());
    let mut paused = untimed("foobar2000.exe", title, false);
    (paused.track.artist, paused.track.album) = (String::new(), String::new());
    vec![playing, paused]
}

fn look(fake: &mut Fake<Music>, name: &str) {
    for surface in [page(), widget()] {
        fake.show(&surface);
        assert!(!fake.texts(&surface).is_empty(), "{name}");
        fake.audit(&surface);
    }
}

#[test]
fn every_state_passes_the_audit_in_both_languages() {
    for locale in LOCALES {
        let world = World::default();
        world.cover();
        let mut fake = world.builder().locale(locale).start();
        look(&mut fake, "before anything is known");
        world.play(&mut fake, vec![]);
        look(&mut fake, "nothing plays");
        act(&mut fake, Act::Choosing(true));
        look(&mut fake, "no players");
        world.play(&mut fake, songs(locale));
        look(&mut fake, "a list of players");
        act(&mut fake, Act::Choosing(false));
        look(&mut fake, "a song");
        world.play(&mut fake, songs(locale).split_off(1));
        look(&mut fake, "paused, no position, no artist");
        let mut deaf = songs(locale);
        deaf[0].can = Default::default();
        world.play(&mut fake, deaf);
        look(&mut fake, "a player that takes no command");
        let mut off = world.builder().locale(locale).setting("musicEnabled", false).start();
        look(&mut off, "turned off");
    }
}

#[test]
fn a_very_long_song_is_cut_and_never_breaks_the_page() {
    let world = World::default();
    let mut fake = world.start(vec![]);
    let mut long = session("Spotify.exe", &"很长的歌名".repeat(400), true);
    long.track.artist = "Someone & ".repeat(300);
    long.track.album = "x".repeat(5_000);
    world.play(&mut fake, vec![long]);
    look(&mut fake, "long");
    let json = serde_json::to_string(&fake.render(&widget())).unwrap();
    assert!(json.len() < 60_000, "{}", json.len());
}

fn change(fake: &mut Fake<Music>, values: &[(&str, bool)]) {
    fake.change_settings(values.iter().map(|(key, value)| ((*key).to_owned(), (*value).into())).collect());
}

#[test]
fn the_island_stays_out_only_while_music_plays_and_only_when_asked() {
    let world = World::default();
    let mut fake = world.start(vec![session("a.exe", "Rain", true)]);
    assert!(world.island.stays().is_empty(), "off until the user turns it on");
    change(&mut fake, &[("autoTuckHoldMusic", true)]);
    assert_eq!(world.island.stays(), [true]);
    world.play(&mut fake, vec![session("a.exe", "Snow", true)]);
    assert_eq!(world.island.stays(), [true], "said once");
    world.play(&mut fake, vec![session("a.exe", "Snow", false)]);
    assert_eq!(world.island.stays(), [true, false]);
    world.play(&mut fake, vec![session("a.exe", "Snow", true)]);
    change(&mut fake, &[("musicEnabled", false)]);
    assert_eq!(world.island.stays(), [true, false, true, false]);
}

#[test]
fn a_player_without_a_song_shows_no_cover_in_its_notice() {
    let world = World::default();
    world.cover();
    let mut silent = session("a.exe", "", true);
    (silent.artwork, silent.artwork_version) = (true, 1);
    let mut fake = world.start(vec![silent]);
    fake.show(&page());
    fake.command("show");
    let shown = fake.banner(music::SONG).expect("a notice");
    assert_eq!(shown.icon, Some(IconSource::Name("music".to_owned())));
}
