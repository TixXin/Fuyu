use std::fs;

use fuyu_kernel::{
    settings::Settings,
    system::update::prefs::{read_prefs_and_channel, UpdateChannel, UPDATE_CHANNEL_KEY},
};
use serde_json::json;

use super::keep_channel_in;

#[test]
fn the_background_follows_a_kept_channel_and_gets_the_earlier_one_back() {
    let home = std::env::temp_dir().join(format!("fuyu-keep-channel-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let file = home.join("settings.json");
    let keys = || serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&file).unwrap()).unwrap()["keys"].clone();
    let background = || read_prefs_and_channel(&Settings::parse(&fs::read_to_string(&file).unwrap()), "0.4.1-beta.2", 0).1;
    let keep = |channel: Option<&str>| keep_channel_in(&home, channel.map(str::to_owned));

    assert!(keep(Some("stable")).is_err());
    let settings = json!({ "app": "fuyu", "version": 1, "keys": { "fuyu-locale": "en" } });
    fs::write(&file, settings.to_string()).unwrap();
    assert_eq!(background(), UpdateChannel::Beta);

    assert_eq!(keep(Some("stable")), Ok(None));
    assert_eq!(background(), UpdateChannel::Stable);
    assert_eq!(keep(Some("beta")), Ok(Some("stable".into())));
    assert_eq!(background(), UpdateChannel::Beta);
    assert_eq!(keep(None), Ok(Some("beta".into())));
    assert!(keys().get(UPDATE_CHANNEL_KEY).is_none());
    assert_eq!(keys()["fuyu-locale"], "en");
    let _ = fs::remove_dir_all(&home);
}
