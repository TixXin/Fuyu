use fuyu_plugin::api::{Inbound, Outbound, SettingsOptions, SettingsQuery, Start, raw};
use fuyu_plugin::Runtime;
use fuyu_system_capture::screen::{Display, Displays, Rect};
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
            values: [("screen".into(), json!(screen))].into(),
        },
        None => SettingsQuery {
            key: "screen".into(), options_from: "screens".into(), values: Default::default(),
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
    serde_json::from_str(body.get()).unwrap()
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
        let screens = answer(&mut runtime, 6, call, vec![wide.clone()]);
        assert_eq!(screens.items[0]["value"], "wide");
        assert_eq!(screens.items[0]["zh"], format!("wide · 1920×1080 {unit}"));
    }
}
