use super::*;

#[test]
fn the_last_list_is_shown_with_its_time_when_nothing_answers() {
    let dir = std::env::temp_dir().join(format!("fuyu-theme-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(THEMES_COPY_FILE);
    let theme = |id: &str| json!({ "id": id, "appearance": {} });
    let local = || vec![theme("acme.neon.cyber")];
    let both = || vec![theme("focusd.black"), theme("acme.neon.cyber")];
    let offline = |local| market_with_plugin_themes(Err("offline".into()), local, Some(&path), 2_000);

    assert_eq!(offline(Vec::new()), Err("offline".to_owned()));
    assert_eq!(offline(local()), Ok(ThemeMarket { themes: local(), offline: true, saved_at: None }));

    let live = market_with_plugin_themes(Ok(vec![theme("focusd.black")]), local(), Some(&path), 1_000);
    assert_eq!(live, Ok(ThemeMarket { themes: both(), offline: false, saved_at: None }));
    assert_eq!(offline(local()), Ok(ThemeMarket { themes: both(), offline: true, saved_at: Some(1_000) }));
    assert_eq!(offline(Vec::new()).unwrap().themes, vec![theme("focusd.black")]);

    let emptied = market_with_plugin_themes(Ok(Vec::new()), Vec::new(), Some(&path), 3_000).unwrap();
    assert_eq!((emptied.themes.len(), offline(Vec::new()).unwrap().saved_at), (0, Some(1_000)));

    fs::write(&path, b"{ broken").unwrap();
    assert_eq!(offline(Vec::new()), Err("offline".to_owned()));
    let _ = fs::remove_dir_all(&dir);
}
