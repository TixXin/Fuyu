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
    switch(home, choice).unwrap();
    assert_eq!(background(home).0, UpdateChannel::Stable);
    write_settings(home, Some("stable"), RUNNING, 1000);
}

#[test]
fn a_cancelled_installer_gives_the_channel_back_before_the_background_checks() {
    for channel in [Some("beta"), None] {
        let home = home_on("cancelled", channel);
        go_back(&home, channel);
        settle(&home, None, RUNNING);
        assert_eq!(background(&home), (UpdateChannel::Beta, Some("0.4.1-beta.3".into())));

        write_settings(&home, channel, "0.4.1-beta.3", 9000);
        settle(&home, None, RUNNING);
        let earlier = take(&home, None, false).expect("the page still hears about it after a check and another start");
        assert_eq!(earlier, EarlierChoice { channel: channel.map(str::to_owned), skipped_version: Some("0.4.1-beta.3".into()) });
        assert_eq!(take(&home, None, false), None);
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn going_back_that_worked_is_not_undone() {
    for (name, running, checked_at) in [("older", "0.4.0", 1000), ("newer", "0.4.1", 1000), ("same-again", RUNNING, 5000)] {
        let home = home_on(name, Some("beta"));
        go_back(&home, Some("beta"));
        write_settings(&home, Some("stable"), RUNNING, checked_at);
        settle(&home, None, running);
        assert_eq!(background(&home), (UpdateChannel::Stable, Some(RUNNING.into())), "{name}");
        assert_eq!(take(&home, None, false), None);
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn an_install_that_failed_while_running_is_undone_at_once() {
    let home = home_on("failed", Some("beta"));
    go_back(&home, Some("beta"));
    assert_eq!(take(&home, None, false), None, "the installer may still be running");
    undo(&home, None);
    assert_eq!(background(&home).0, UpdateChannel::Beta);
    assert!(take(&home, None, true).is_some());

    go_back(&home, Some("beta"));
    assert!(take(&home, None, true).is_some(), "the page that asked knows that it failed");
    assert_eq!(background(&home).0, UpdateChannel::Beta);
    let _ = fs::remove_dir_all(&home);
}
