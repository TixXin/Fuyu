use std::collections::HashMap;

use super::super::{names::Names, number::song_number, *};

fn named(names: &mut Names, players: &[(u64, &str, &str)]) -> Vec<String> {
    let found: Vec<Found> = players
        .iter()
        .map(|(key, app, _)| Found {
            key: *key,
            app: (*app).into(),
            current: false,
        })
        .collect();
    let songs: HashMap<u64, Track> = players
        .iter()
        .map(|(key, _, title)| {
            let title = (*title).to_owned();
            let track = Track {
                title,
                ..Track::default()
            };
            (*key, track)
        })
        .collect();
    let ids = names.assign(&found, |key| songs[&key].clone());
    for (one, id) in found.iter().zip(&ids) {
        names.remember(id, &songs[&one.key]);
    }
    ids
}

#[test]
fn a_player_keeps_its_name_and_a_second_copy_gets_its_own() {
    let mut names = Names::default();
    assert_eq!(named(&mut names, &[(1, "a.exe", "x")]), ["a.exe"]);
    let both = [(2, "a.exe", "y"), (1, "a.exe", "x"), (3, "b.exe", "z")];
    assert_eq!(named(&mut names, &both), ["a.exe#2", "a.exe", "b.exe"]);
    let left = [(2, "a.exe", "x")];
    assert_eq!(named(&mut names, &left), ["a.exe#2"]);
    let another = [(2, "a.exe", "x"), (9, "a.exe", "w")];
    assert_eq!(named(&mut names, &another), ["a.exe#2", "a.exe#3"]);
}

#[test]
fn the_name_survives_a_restart_and_a_reconnect() {
    let mut names = Names::default();
    named(&mut names, &[(1, "a.exe", "x")]);
    assert_eq!(named(&mut names, &[(7, "a.exe", "other")]), ["a.exe"]);
    assert!(named(&mut names, &[]).is_empty());
    assert_eq!(named(&mut names, &[(8, "a.exe", "new")]), ["a.exe"]);
}

#[test]
fn two_copies_are_told_apart_by_their_song_and_never_guessed() {
    let mut names = Names::default();
    named(&mut names, &[(1, "a.exe", "x"), (2, "a.exe", "y")]);
    let swapped = [(3, "a.exe", "y"), (4, "a.exe", "x")];
    assert_eq!(named(&mut names, &swapped), ["a.exe#2", "a.exe"]);
    let alike = [(5, "a.exe", "x"), (6, "a.exe", "x")];
    assert_eq!(named(&mut names, &alike), ["a.exe#3", "a.exe#4"]);
    assert_eq!(named(&mut names, &[(7, "a.exe", "w")]), ["a.exe#5"]);
}

#[test]
fn a_player_the_system_does_not_name_still_gets_a_name() {
    let mut names = Names::default();
    let two = [(1, "", "x"), (2, "", "y")];
    assert_eq!(named(&mut names, &two), ["session", "session#2"]);
}

#[test]
fn the_number_of_a_song_is_found_among_the_genres() {
    let number = |genres: &[&str]| song_number(genres.iter().map(|one| (*one).to_owned()));
    assert_eq!(
        number(&["Pop", " NCM-487885426 "]).as_deref(),
        Some("NCM-487885426")
    );
    assert_eq!(number(&["QQ-002Abc"]).as_deref(), Some("QQ-002Abc"));
    assert_eq!(number(&["Hip-Hop", "NCM-", "NCM-12 34"]), None);
}
