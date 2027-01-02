use super::super::{
    sounding::{Audible, Own, sounding},
    *,
};

fn program(pid: u32, parent: u32, name: &str) -> Program {
    Program {
        pid,
        parent,
        name: name.into(),
    }
}

fn loud(pid: u32) -> Output {
    Output {
        pid,
        active: true,
        peak: 0.3,
    }
}

fn own() -> Own {
    Own {
        pid: 50,
        program: "island.exe".into(),
    }
}

fn programs() -> Vec<Program> {
    vec![
        program(2, 0, "explorer.exe"),
        program(10, 2, "player.exe"),
        program(11, 10, "player.exe"),
        program(12, 11, "player.exe"),
        program(20, 2, "shell.exe"),
        program(21, 20, "msedgewebview2.exe"),
        program(22, 21, "msedgewebview2.exe"),
        program(30, 2, "svchost.exe"),
        program(50, 2, "island.exe"),
        program(51, 50, "msedgewebview2.exe"),
        program(52, 50, "tunes.exe"),
        program(60, 2, "Fuyu.exe"),
    ]
}

fn heard(outputs: &[Output], apps: &[&str]) -> Vec<(u32, String, bool)> {
    let apps: Vec<String> = apps.iter().map(|app| (*app).to_owned()).collect();
    let mut audible = Audible::default();
    sounding(outputs, &programs(), &own(), &apps, &mut audible, 0)
        .into_iter()
        .map(|one| (one.pid, one.program, one.audible))
        .collect()
}

#[test]
fn a_helper_counts_as_its_main_program() {
    let outputs = [loud(12), loud(11), loud(22)];
    assert_eq!(
        heard(&outputs, &[]),
        [
            (10, "player.exe".to_owned(), true),
            (20, "shell.exe".to_owned(), true)
        ]
    );
}

#[test]
fn the_system_and_the_island_itself_are_left_out() {
    let outputs = [loud(2), loud(30), loud(50), loud(51), loud(60), loud(99)];
    assert!(heard(&outputs, &[]).is_empty());
    assert_eq!(
        heard(&[loud(52)], &[]),
        [(52, "tunes.exe".to_owned(), true)]
    );
}

#[test]
fn a_program_with_a_session_is_left_out() {
    let outputs = [loud(10), loud(52)];
    let left = [(52, "tunes.exe".to_owned(), true)];
    assert_eq!(heard(&outputs, &["Player.exe"]), left);
    assert_eq!(heard(&outputs, &["Maker.Player_8x!App"]), left);
    assert_eq!(heard(&outputs, &["C:\\Apps\\player.exe"]), left);
    assert_eq!(heard(&outputs, &["myplayer.exe"]).len(), 2);
}

#[test]
fn session_matching_uses_whole_tokens_and_known_system_aliases() {
    let list = vec![
        program(70, 2, "app.exe"),
        program(71, 2, "music.exe"),
        program(72, 2, "Media.Player.exe"),
        program(73, 2, "Spotify.exe"),
        program(74, 2, "Foo.Player.exe"),
        program(75, 2, "io.github.my_player"),
    ];
    let outputs = [loud(70), loud(71), loud(72), loud(73), loud(74), loud(75)];
    let apps = vec![
        "Maker.Player_8x!App".to_owned(),
        "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic".to_owned(),
        "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".to_owned(),
        "Maker.Foo.Player_8wekyb3d8bbwe!App".to_owned(),
        "io.github.my_player".to_owned(),
    ];
    let mut audible = Audible::default();
    let names: Vec<String> = sounding(&outputs, &list, &own(), &apps, &mut audible, 0)
        .into_iter()
        .map(|one| one.program)
        .collect();
    assert_eq!(names, ["app.exe", "music.exe"]);
}

#[test]
fn a_short_silence_still_counts_as_sound_and_a_stop_does_not() {
    let mut audible = Audible::default();
    let quiet = Output {
        peak: 0.0,
        ..loud(10)
    };
    let stopped = Output {
        active: false,
        ..loud(10)
    };
    let mut at = |output: Output, now: i64| {
        let found = sounding(&[output], &programs(), &own(), &[], &mut audible, now);
        found.first().map(|one| one.audible)
    };
    assert_eq!(at(quiet, 0), Some(false));
    assert_eq!(at(loud(10), 1_000), Some(true));
    assert_eq!(at(quiet, 3_500), Some(true));
    assert_eq!(at(quiet, 3_501), Some(false));
    assert_eq!(at(loud(10), 4_000), Some(true));
    assert_eq!(at(stopped, 4_100), Some(false));
    assert_eq!(at(quiet, 4_200), Some(false));
}

#[test]
fn asking_reads_the_outputs_once_and_leaves_the_players_with_a_session_out() {
    let fake = super::fake::Fake::with(vec![super::fake::player(1, "tunes.exe", "a")]);
    fake.state().outputs = vec![loud(12), loud(52)];
    fake.state().programs = programs();
    let media = super::fake::media(&fake);
    let found = media.sounding().expect("asked");
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].pid, found[0].program.as_str()),
        (10, "player.exe")
    );
}
