use std::{
    fs,
    path::{Path, PathBuf},
};

use super::*;

#[test]
fn the_cli_sits_inside_the_outer_app_bundle_on_a_mac() {
    assert_eq!(
        mac_cli_path(Path::new("/Applications/Orca.app/Contents/MacOS/Orca")),
        PathBuf::from("/Applications/Orca.app/Contents/Resources/bin/orca")
    );
    assert_eq!(
        mac_cli_path(Path::new("/Applications/Orca.app/Contents/Frameworks/Orca Helper.app/Contents/MacOS/Orca Helper")),
        PathBuf::from("/Applications/Orca.app/Contents/Resources/bin/orca")
    );
    assert_eq!(mac_cli_path(Path::new("/usr/local/bin/orca")), PathBuf::new());
    assert_eq!(
        windows_cli_path(Path::new("C:/Apps/orca/Orca.exe")),
        PathBuf::from("C:/Apps/orca/resources/bin/orca.exe")
    );
}

#[test]
fn bot_chats_are_named_after_the_bot_folder() {
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/tixxinblog").as_deref(), Some("tixxinblog"));
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/tixxinblog/").as_deref(), Some("tixxinblog"));
    assert_eq!(bot_of_folder(r"C:\Users\a\.orca\bots\ranger").as_deref(), Some("ranger"));
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/tixxinblog/memory"), None);
    assert_eq!(bot_of_folder("/Users/a/projects/bots/tixxinblog"), None);
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/x & calc"), None);
}

#[test]
fn hook_inputs_name_their_session_under_each_agents_field() {
    assert_eq!(record_session_id(r#"{"conversationId":"3030c112","cwd":"/a"}"#).as_deref(), Some("3030c112"));
    assert_eq!(record_session_id(r#"{"sessionId":"s9"}"#).as_deref(), Some("s9"));
    assert_eq!(record_session_id(r#"{"session_id":"","conversationId":"c1"}"#).as_deref(), Some("c1"));
    assert_eq!(record_session_id(r#"{"cwd":"/a"}"#), None);
    assert!(is_chat_id("c541942d-929b-4520-9955-81d35d592483"));
    assert!(!is_chat_id(""));
    assert!(!is_chat_id("a b"));
    assert!(!is_chat_id("../x"));
}

#[test]
fn a_session_finds_the_orca_chat_its_hook_ran_in() {
    let app_dir = std::env::temp_dir().join(format!("fuyu-orca-chats-{}", std::process::id()));
    let chats = app_dir.join(CHATS_DIR_NAME);
    fs::create_dir_all(&chats).unwrap();
    fs::write(chats.join("c541942d-929b.json"), r#"{"conversationId":"3030c112","hookEventName":"Stop"}"#).unwrap();
    fs::write(chats.join("a93c5ccb.json"), r#"{"session_id":"s1"}"#).unwrap();
    fs::write(chats.join("bad name.json"), r#"{"session_id":"s2"}"#).unwrap();
    assert_eq!(chat_for(&app_dir, "3030c112").as_deref(), Some("c541942d-929b"));
    assert_eq!(chat_for(&app_dir, "s1").as_deref(), Some("a93c5ccb"));
    assert_eq!(chat_for(&app_dir, "s2"), None);
    assert_eq!(chat_for(&app_dir, "missing"), None);
    assert_eq!(terminal_handle_for(&app_dir, "s1"), None);
    let _ = fs::remove_dir_all(&app_dir);
}
