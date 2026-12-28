use fuyu_plugin::api::{Inbound, Outbound, Setting, SettingsOptions, SettingsQuery, Start, raw};
use fuyu_plugin::{Point, Runtime, Surface, fake::Fake};
use fuyu_system_capture::screen::{Display, Displays, Rect, ScreenV1};
use serde_json::json;
use settings_options_rust::Demo;

fn display(id: &str, width: i32, height: i32, primary: bool) -> Display {
    let bounds = Rect::new(0, 0, width, height);
    Display::new(id.into(), bounds, bounds, 2.0, primary)
}

fn ask(runtime: &mut Runtime<Demo>, id: u64, screen: Option<&str>) -> u64 {
    let query = match screen {
        Some(screen) => SettingsQuery {
            key: "layout".into(), options_from: "layouts".into(),
            values: [("screen".into(), json!(screen))].into(), query: String::new(),
        },
        None => SettingsQuery {
            key: "screen".into(), options_from: "screens".into(), values: Default::default(), query: String::new(),
        },
    };
    let batch = runtime.turn(vec![Ok(Inbound::settings_options(id, &query).unwrap())]);
    let [Outbound::Call { id: call, service, method, during, .. }] = batch.as_slice() else { panic!() };
    assert_eq!((&**service, &**method, *during), ("screen/v1", "displays", Some(id)));
    *call
}

fn answer(runtime: &mut Runtime<Demo>, id: u64, call: u64, screens: Vec<Display>) -> SettingsOptions {
    let body = raw(&Displays::new(screens)).unwrap();
    let batch = runtime.turn(vec![Ok(Inbound::Done { id: call, body })]);
    let [Outbound::Done { id: reply, body }] = batch.as_slice() else { panic!() };
    assert_eq!(*reply, id);
    let options: SettingsOptions = serde_json::from_str(body.get()).unwrap();
    Setting::check_options(&options.items).unwrap();
    options
}

#[test]
fn unplugging_keeps_the_selection_and_cancellation_reaches_the_screen_service() {
    let wide = display("wide", 1920, 1080, true);
    let tall = display("tall", 1080, 1920, false);
    for (system, unit) in [("windows", "px"), ("macos", "pt")] {
        let mut runtime = Runtime::<Demo>::default();
        runtime.turn(vec![Ok(Inbound::Start(Box::new(Start::new(1).with_system(system.into()))))]);
        let first = ask(&mut runtime, 2, Some("wide"));
        let cancelled = runtime.turn(vec![Ok(Inbound::Cancel { id: 2 })]);
        assert!(matches!(&cancelled[..], [Outbound::Cancel { id }] if *id == first));
        let call = ask(&mut runtime, 3, Some("tall"));
        let rows = answer(&mut runtime, 3, call, vec![wide.clone(), tall.clone()]);
        assert_eq!(rows.items, [json!("1 × 1"), json!("1 × 2"), json!("1 × 3")]);
        let call = ask(&mut runtime, 4, Some("tall"));
        let columns = answer(&mut runtime, 4, call, vec![wide.clone()]);
        assert_eq!(columns.items, [json!("1 × 1"), json!("2 × 1"), json!("3 × 1")]);
        let call = ask(&mut runtime, 5, Some("tall"));
        assert!(answer(&mut runtime, 5, call, vec![]).items.is_empty());
        let call = ask(&mut runtime, 6, None);
        let screens = answer(&mut runtime, 6, call, vec![
            tall.clone(), display("primary", 900, 1600, false), wide.clone(),
            display("tall", 1280, 720, false),
        ]);
        let follow = json!({ "value": "primary", "zh": "跟随主屏", "en": "Follow primary" });
        let portrait = format!("tall · 1080×1920 {unit}");
        let landscape = format!("wide · 1920×1080 {unit}");
        assert_eq!(screens.key, "screen");
        assert_eq!(screens.items, [
            follow.clone(),
            json!({ "value": "tall", "zh": portrait, "en": portrait }),
            json!({ "value": "wide", "zh": landscape, "en": landscape }),
        ]);
        let call = ask(&mut runtime, 7, None);
        let single = answer(&mut runtime, 7, call, vec![wide.clone()]);
        assert_eq!(single.items, [follow.clone(), json!({ "value": "wide", "zh": landscape, "en": landscape })]);
        let call = ask(&mut runtime, 8, None);
        assert_eq!(answer(&mut runtime, 8, call, vec![]).items, [follow]);
    }
}

#[test]
fn following_tracks_the_primary_flag_while_a_fixed_id_stays_put() {
    let mut runtime = Runtime::<Demo>::default();
    runtime.turn(vec![Ok(Inbound::Start(Box::new(Start::new(1))))]);
    let mut layouts = |id, screen: &str, displays: &[Display]| {
        let call = ask(&mut runtime, id, Some(screen));
        let result = answer(&mut runtime, id, call, displays.to_vec());
        assert_eq!(result.key, "layout");
        result.items
    };
    let rows = [json!("1 × 1"), json!("1 × 2"), json!("1 × 3")];
    let columns = [json!("1 × 1"), json!("2 × 1"), json!("3 × 1")];
    let mut screens = [
        display("primary", 900, 1600, false),
        display("wide", 1920, 1080, true),
        display("tall", 1080, 1920, false),
        display("tall", 1280, 720, false),
    ];
    assert_eq!(layouts(2, "tall", &screens), rows);
    assert_eq!(layouts(3, "primary", &screens), columns);
    screens[1].primary = false;
    screens[2].primary = true;
    assert_eq!(layouts(4, "primary", &screens), rows);
    assert_eq!(layouts(5, "wide", &screens), columns);
    assert_eq!(layouts(6, "primary", &screens[..2]), rows);
    assert_eq!(layouts(7, "primary", &screens[1..2]), columns);
    assert!(layouts(8, "primary", &[]).is_empty());
}

#[test]
fn preview_follows_reconnections_without_overwriting_the_screen_or_layout() {
    let mut host = Fake::<Demo>::new().setting("screen", "tall").setting("layout", "1 × 2").start();
    let page = Surface::new(Point::Settings, "current");
    let preview = |host: &mut Fake<Demo>| host.texts(&page).join("\n");
    let mut screens = Displays::new(vec![
        display("primary", 900, 1600, false),
        display("wide", 1920, 1080, true),
        display("tall", 1080, 1920, false),
    ]);
    host.emit(ScreenV1::displays(), &screens);
    assert!(preview(&mut host).starts_with("tall · 1080×1920 px"));
    let tall = screens.displays.pop().unwrap();
    host.emit(ScreenV1::displays(), &screens);
    let disconnected = preview(&mut host);
    assert!(disconnected.starts_with("wide · 1920×1080 px") && disconnected.contains("所选屏幕已断开"));
    screens.displays.push(tall);
    host.emit(ScreenV1::displays(), &screens);
    assert!(preview(&mut host).contains("1 × 2"));
    host.change_settings([("screen".into(), json!("primary"))].into());
    let wide = preview(&mut host);
    assert!(wide.starts_with("wide · 1920×1080 px") && wide.contains("1 × 1"));
    assert!(!wide.contains("已断开"));
    screens.displays[1].primary = false;
    screens.displays[2].primary = true;
    host.emit(ScreenV1::displays(), &screens);
    let tall = preview(&mut host);
    assert!(tall.starts_with("tall · 1080×1920 px") && tall.contains("1 × 2"));
    screens.displays.truncate(2);
    host.emit(ScreenV1::displays(), &screens);
    assert!(preview(&mut host).starts_with("primary · 900×1600 px"));
    host.emit(ScreenV1::displays(), &Displays::new(vec![]));
    assert!(preview(&mut host).contains("没有可用屏幕"));
    assert!(host.calls().is_empty() && host.saved().is_none());
}
