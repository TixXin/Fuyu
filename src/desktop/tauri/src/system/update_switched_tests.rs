use std::{
    fs,
    path::{Path, PathBuf},
};

use fuyu_kernel::{
    settings::Settings,
    system::update::prefs::{read_prefs_and_channel, UpdateChannel},
};
use serde_json::json;

use super::*;

const RUNNING: &str = "0.4.1-beta.2";

fn home_on(name: &str, channel: Option<&str>) -> PathBuf {
    let home = std::env::temp_dir().join(format!("fuyu-switched-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    write_settings(&home, channel, "0.4.1-beta.3", 1000);
    home
}

fn write_settings(home: &Path, channel: Option<&str>, skipped: &str, checked_at: i64) {
    let prefs = json!({ "skippedVersion": skipped, "lastCheckedAt": checked_at }).to_string();
    let mut keys = json!({ "fuyu-update-preferences": prefs });
    if let Some(channel) = channel {
        keys["fuyu-update-channel"] = channel.into();
    }
    fs::write(home.join("settings.json"), json!({ "app": "fuyu", "version": 1, "keys": keys }).to_string()).unwrap();
}

fn background(home: &Path) -> (UpdateChannel, Option<String>) {
    let settings = Settings::parse(&fs::read_to_string(home.join("settings.json")).unwrap());
    let (prefs, channel) = read_prefs_and_channel(&settings, RUNNING, 0);
    (channel, prefs.skipped_version)
}

fn go_back(home: &Path, channel: Option<&str>) {
    let choice = Switched {
        from_version: RUNNING.into(),
        skipped_version: Some("0.4.1-beta.3".into()),
        channel: channel.map(str::to_owned),
        to_stable: true,
        checked_at: vec![Some(1000)],
        ..Switched::default()
    };
    switch(home, None, choice).unwrap();
}

fn start(home: &Path, version: &str) {
    switched::judge(home, version);
    put_back(home, None);
}

fn earlier(channel: Option<&str>) -> EarlierChoice {
    EarlierChoice { channel: channel.map(str::to_owned), skipped_version: Some("0.4.1-beta.3".into()) }
}

const STABLE: (UpdateChannel, Option<&str>) = (UpdateChannel::Stable, Some(RUNNING));
const BEFORE: (UpdateChannel, Option<&str>) = (UpdateChannel::Beta, Some("0.4.1-beta.3"));

fn assert_background(home: &Path, (channel, skipped): (UpdateChannel, Option<&str>)) {
    assert_eq!(background(home), (channel, skipped.map(str::to_owned)));
}

#[test]
fn a_cancelled_installer_gives_the_channel_back_before_the_background_checks() {
    for channel in [Some("beta"), None] {
        let home = home_on("cancelled", channel);
        go_back(&home, channel);
        assert_background(&home, STABLE);
        start(&home, RUNNING);
        assert_background(&home, BEFORE);
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn installing_a_newer_version_after_a_cancelled_installer_gives_the_channel_back_too() {
    let home = home_on("cancelled-then-newer", Some("beta"));
    go_back(&home, Some("beta"));
    start(&home, "0.4.1");
    assert_background(&home, BEFORE);
    assert_eq!(put_back(&home, None), Some(earlier(Some("beta"))));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_note_that_cannot_be_removed_is_reported_so_the_page_can_try_again() {
    let home = home_on("note-in-use", Some("beta"));
    fs::create_dir_all(home.join("backups/rollback-switch-failed.json/in-the-way")).unwrap();
    assert!(switched::forget_failed(&home).is_err());
    fs::remove_dir_all(home.join("backups/rollback-switch-failed.json")).unwrap();
    assert!(switched::forget_failed(&home).is_ok());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_page_still_hears_about_it_after_a_check_and_an_update_and_until_it_says_so() {
    let home = home_on("late-page", Some("beta"));
    go_back(&home, Some("beta"));
    start(&home, RUNNING);
    write_settings(&home, Some("beta"), "0.4.1-beta.3", 9000);
    start(&home, "0.4.1-beta.4");
    assert_eq!(put_back(&home, None), Some(earlier(Some("beta"))));
    assert_eq!(put_back(&home, None), Some(earlier(Some("beta"))), "a page that closed before writing asks again");
    switched::forget_failed(&home).unwrap();
    assert_eq!(put_back(&home, None), None);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn going_back_that_worked_is_not_undone() {
    for (name, running, checked_at) in [("older", "0.4.0", 1000), ("newer", "0.4.1", 5000), ("same-again", RUNNING, 5000)] {
        let home = home_on(name, Some("beta"));
        go_back(&home, Some("beta"));
        write_settings(&home, Some("stable"), RUNNING, checked_at);
        start(&home, running);
        assert_background(&home, STABLE);
        start(&home, RUNNING);
        assert_eq!(put_back(&home, None), None, "{name}");
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn a_settings_file_that_cannot_be_read_or_written_is_tried_again_later() {
    let home = home_on("damaged", None);
    go_back(&home, None);
    let good = fs::read_to_string(home.join("settings.json")).unwrap();
    fs::write(home.join("settings.json"), "damaged").unwrap();
    start(&home, RUNNING);
    assert_eq!(put_back(&home, None), None);
    fs::write(home.join("settings.json"), &good).unwrap();
    start(&home, RUNNING);
    assert_background(&home, BEFORE);

    go_back(&home, None);
    switched::fail(&home);
    fs::write(home.join("settings.json"), "damaged").unwrap();
    assert_eq!(put_back(&home, None), None);
    write_settings(&home, Some("stable"), RUNNING, 9000);
    start(&home, RUNNING);
    assert_background(&home, BEFORE);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn nothing_is_changed_when_the_earlier_choice_cannot_be_noted() {
    let home = home_on("no-note", Some("beta"));
    fs::write(home.join("backups"), "in the way").unwrap();
    assert!(switch(&home, None, Switched { from_version: RUNNING.into(), to_stable: true, ..Switched::default() }).is_err());
    assert_background(&home, BEFORE);
    let _ = fs::remove_dir_all(&home);
}
