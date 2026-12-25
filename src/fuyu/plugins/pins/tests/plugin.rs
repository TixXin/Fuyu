mod actions;
mod desk;

use desk::{Desk, PICTURE};
use fuyu_contracts_capture::pins::PinsV1;
use fuyu_plugin::api::Contract;
use fuyu_plugin::fake::{Call, Fake, assert_texts};
use fuyu_plugin::{Failure, Plugin};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_capture::pin_window::{Hide, Listed, PinEvent, PinWindowV1, Shown};
use fuyu_system_capture::screen::Point;
use fuyu_system_image::Source;
use fuyu_system_image::image::{Axis, ImageV1, Output, Step, Turn};
use fuyu_system_input::clipboard::{Content, Data};
use pins::Pins;
use serde_json::json;

fn state_of(pins: &[u64]) -> serde_json::Value {
    let pins: Vec<_> = pins.iter().map(|n| json!({ "n": n, "at": { "x": 10, "y": 20 }, "zoom": 2.0, "opacity": 0.5 })).collect();
    json!({ "pins": pins, "next": 9, "kept": true })
}

#[test]
fn texts_match_and_the_service_is_provided() {
    assert_texts(Pins::TEXT);
    let desk = Desk::new();
    let fake = desk.start();
    assert!(fake.serves().iter().any(|name| name == PinsV1::NAME));
}

#[test]
fn a_picture_handed_over_is_copied_and_shown_where_it_was() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/shots/a.png", Some(Point { x: 7, y: 8 }));

    let runs = desk.image.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].source, Source::Path("C:/shots/a.png".to_owned()));
    assert!(matches!(&runs[0].output, Output::File(file) if file == "pins/pin-1-0.png"));

    let shown = desk.windows.pin("pin-1").expect("window");
    assert_eq!(shown.path, "pins/pin-1-0.png");
    assert_eq!(shown.shown.at, Point { x: 7, y: 8 });
    assert_eq!((shown.shown.zoom, shown.shown.opacity, shown.shown.folded), (1.0, 1.0, false));
    assert!(shown.focus);
    let labels: Vec<_> = shown.menu.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(
        labels,
        ["copy", "save", "actual", "annotate", "text", "left", "right", "flipX", "flipY", "beautify", "fold", "through", "hide", "close", "closeAll"]
    );
    assert!(shown.menu[2].disabled, "already at its own size");
    assert_eq!(fake.saved().expect("state")["pins"][0]["n"], 1);
}

#[test]
fn the_copied_picture_is_pinned_and_an_empty_clipboard_is_told() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("clipboard");
    assert_eq!(fake.banner("notice").expect("banner").title, "剪贴板里没有图片");
    assert!(desk.windows.pins().is_empty());

    let held = desk.blob.put("test-plugin", PICTURE.to_vec());
    desk.clipboard.copy(Content { image: Some(Data::Blob(held)), ..Content::default() }, false);
    fake.command("clipboard");
    assert_eq!(desk.image.runs()[0].source, Source::Blob(held));
    assert_eq!(desk.windows.pins().len(), 1);
    assert_eq!(desk.windows.pins()[0].shown.id, "pin-2", "the number of the failed try is not used again");
}

#[test]
fn only_twenty_stay_and_the_oldest_goes_with_its_picture() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.file("pins/pin-1-0.png");
    for index in 0..21 {
        desk.pin(&mut fake, &format!("C:/shots/{index}.png"), None);
    }
    let ids: Vec<_> = desk.windows.pins().into_iter().map(|pin| pin.shown.id).collect();
    assert_eq!(ids.len(), 20);
    assert_eq!((ids[0].as_str(), ids[19].as_str()), ("pin-2", "pin-21"));
    assert!(!desk.has("pins/pin-1-0.png"));
}

#[test]
fn what_the_hand_did_is_kept_and_the_menu_follows() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    let moved = Shown { id: "pin-1".to_owned(), at: Point { x: 300, y: 40 }, zoom: 2.5, opacity: 0.4, folded: false, scale: 1.0 };
    assert_eq!(fake.emit(PinWindowV1::events(), &PinEvent::Changed(moved.clone())), 1);

    let saved = &fake.saved().expect("state")["pins"][0];
    assert_eq!(saved["at"], json!({ "x": 300, "y": 40 }));
    assert_eq!((saved["zoom"].as_f64(), saved["folded"].as_bool()), (Some(2.5), Some(false)));
    assert!(!desk.windows.pin("pin-1").expect("window").menu[2].disabled);

    fake.emit(PinWindowV1::events(), &PinEvent::Changed(Shown { folded: true, ..moved }));
    let menu = desk.windows.pin("pin-1").expect("window").menu;
    let off: Vec<_> = menu.iter().filter(|entry| entry.disabled).map(|entry| entry.id.as_str()).collect();
    assert_eq!(off, ["actual", "annotate", "left", "right", "flipX", "flipY", "beautify"]);
    assert_eq!(menu[10].label, "还原");
}

#[test]
fn pins_come_back_after_a_restart_as_they_were() {
    let desk = Desk::new();
    desk.file("pins/pin-3-0.png");
    let fake = desk.with_state(state_of(&[3, 5]));
    let back = desk.windows.pins();
    assert_eq!(back.iter().map(|pin| pin.shown.id.as_str()).collect::<Vec<_>>(), ["pin-3", "pin-5"]);
    assert_eq!(back[0].path, "pins/pin-3-0.png");
    assert_eq!((back[0].shown.zoom, back[0].shown.opacity, back[0].shown.at), (2.0, 0.5, Point { x: 10, y: 20 }));
    assert!(!back[0].focus);
    drop(fake);
}

#[test]
fn a_restart_of_the_plugin_leaves_the_windows_alone() {
    let desk = Desk::new();
    let mut first = desk.with_state(state_of(&[3]));
    desk.choose(&mut first, "pin-3", "through");
    desk.with_state(state_of(&[3]));
    assert_eq!(desk.windows.pins().len(), 1);
    assert!(desk.windows.pin("pin-3").expect("window").click_through, "it was not opened anew");
}

#[test]
fn with_restoring_off_the_kept_pictures_are_dropped() {
    let desk = Desk::new();
    desk.file("pins/pin-3-0.png");
    let fake = desk.fake().setting("restorePins", false).state(state_of(&[3])).start();
    assert!(desk.windows.pins().is_empty());
    assert!(!desk.has("pins/pin-3-0.png"));
    assert_eq!(fake.saved().expect("state")["pins"], json!([]));
}

#[test]
fn pictures_nothing_lists_are_removed_but_never_without_a_list() {
    let desk = Desk::new();
    for file in ["pins/pin-2-0.png", "pins/pin-3-0.png", "pins/pin-3-1.png", "pins/mine.png"] {
        desk.file(file);
    }
    desk.fake().start();
    assert!(desk.has("pins/pin-2-0.png"), "nothing was saved yet, so nothing is known to be unused");

    let mut state = state_of(&[3]);
    state["pins"][0]["rev"] = json!(1);
    desk.fake().state(state).start();
    assert!(!desk.has("pins/pin-2-0.png") && !desk.has("pins/pin-3-0.png"));
    assert!(desk.has("pins/pin-3-1.png") && desk.has("pins/mine.png"));
}

#[test]
fn turning_makes_a_new_file_and_removes_the_old_one() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    desk.file("pins/pin-1-0.png");
    desk.choose(&mut fake, "pin-1", "right");

    let run = desk.image.runs().pop().expect("run");
    assert_eq!(run.source, Source::Path("pins/pin-1-0.png".to_owned()));
    assert_eq!(run.steps, [Step::Rotate(Turn::Right)]);
    assert_eq!(desk.windows.pin("pin-1").expect("window").path, "pins/pin-1-1.png");
    assert!(!desk.has("pins/pin-1-0.png"));
    assert_eq!(fake.saved().expect("state")["pins"][0]["rev"], 1);

    desk.choose(&mut fake, "pin-1", "flipX");
    assert_eq!(desk.image.runs().pop().expect("run").steps, [Step::Flip(Axis::Horizontal)]);
    assert_eq!(desk.windows.pin("pin-1").expect("window").path, "pins/pin-1-2.png");
}

#[test]
fn beautify_uses_the_style_from_the_settings() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("beautifyBackground", "transparent").setting("beautifyRatio", "16:9").start();
    desk.pin(&mut fake, "C:/a.png", None);
    desk.choose(&mut fake, "pin-1", "beautify");
    let steps = desk.image.runs().pop().expect("run").steps;
    assert!(matches!(steps[0], Step::Round(12)));
    assert!(matches!(&steps[1], Step::Padding(padding) if padding.left == 48 && padding.ratio == Some((16, 9))));
    assert!(matches!(steps[2], Step::Shadow(_)));
    assert_eq!(steps.len(), 3, "a clear background adds no step");
}

#[test]
fn an_annotation_replaces_the_picture_when_it_is_done() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    desk.choose(&mut fake, "pin-1", "annotate");
    let asked = desk.windows.annotations().pop().expect("annotate");
    assert_eq!((asked.id.as_str(), asked.to.as_str()), ("pin-1", "pins/pin-1-1.png"));
    assert_eq!(desk.windows.pin("pin-1").expect("window").path, "pins/pin-1-0.png");

    fake.emit(PinWindowV1::events(), &PinEvent::Annotated { id: "pin-1".to_owned(), path: asked.to });
    assert_eq!(desk.windows.pin("pin-1").expect("window").path, "pins/pin-1-1.png");
}

#[test]
fn fold_click_through_hide_and_close() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    desk.pin(&mut fake, "C:/b.png", None);

    desk.choose(&mut fake, "pin-1", "fold");
    assert!(desk.windows.pin("pin-1").expect("window").shown.folded);
    assert_eq!(fake.saved().expect("state")["pins"][0]["folded"], true);
    let runs = desk.image.runs().len();
    desk.choose(&mut fake, "pin-1", "right");
    assert_eq!(desk.image.runs().len(), runs, "a folded pin is not turned");

    desk.choose(&mut fake, "pin-2", "through");
    assert!(desk.windows.pin("pin-2").expect("window").click_through);
    desk.choose(&mut fake, "pin-1", "hide");
    assert!(desk.windows.hidden());
    fake.command("toggle");
    assert!(!desk.windows.hidden());
    assert!(!desk.windows.pin("pin-2").expect("window").click_through);

    fake.command("toggle");
    desk.pin(&mut fake, "C:/c.png", None);
    assert!(!desk.windows.hidden(), "a new pin shows them all");

    desk.file("pins/pin-1-0.png");
    desk.choose(&mut fake, "pin-1", "close");
    assert!(desk.windows.pin("pin-1").is_none());
    assert!(!desk.has("pins/pin-1-0.png"));
    desk.choose(&mut fake, "pin-2", "closeAll");
    assert!(desk.windows.pins().is_empty());
    assert_eq!(fake.saved().expect("state")["pins"], json!([]));
}

#[test]
fn a_window_the_system_closed_is_forgotten() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    fake.emit(PinWindowV1::events(), &PinEvent::Closed { id: "pin-1".to_owned() });
    assert_eq!(fake.saved().expect("state")["pins"], json!([]));
}

#[test]
fn a_window_nothing_lists_is_closed() {
    let desk = Desk::new();
    let mut first = desk.start();
    desk.pin(&mut first, "C:/a.png", None);
    desk.start();
    assert!(desk.windows.pins().is_empty());
}

fn there(n: u64, scale: f32) -> Shown {
    Shown { id: format!("pin-{n}"), at: Point { x: 10, y: 20 }, zoom: 2.0, opacity: 0.5, folded: false, scale }
}

fn asked_to_hide(fake: &Fake<Pins>) -> Vec<bool> {
    let calls = fake.calls().iter().filter(|call| call.service == PinWindowV1::NAME && call.method == "hide");
    calls.map(|call| serde_json::from_value::<Hide>(call.body.clone()).expect("hide").hidden).collect()
}

fn answer_list(fake: &mut Fake<Pins>, listed: &Listed) {
    let is_list = |call: &&Call| call.service == PinWindowV1::NAME && call.method == "list";
    let id = fake.calls().iter().find(is_list).expect("the windows are asked about").id;
    fake.reply(id, listed);
}

#[test]
fn the_first_press_after_a_rest_brings_hidden_pins_back() {
    let desk = Desk::new();
    for (presses, wanted) in [(1, vec![false]), (2, vec![])] {
        let mut fake = desk.without(PinWindowV1::NAME).state(state_of(&[3])).start();
        (0..presses).for_each(|_| fake.command("toggle"));
        assert!(asked_to_hide(&fake).is_empty(), "not before it is known whether they are hidden");
        answer_list(&mut fake, &Listed { pins: vec![there(3, 1.0)], hidden: true });
        assert_eq!(asked_to_hide(&fake), wanted, "{presses}");
    }
}

#[test]
fn a_new_pin_shows_them_all_even_when_the_answer_comes_later() {
    let desk = Desk::new();
    let mut fake = desk.without(PinWindowV1::NAME).state(state_of(&[3])).start();
    desk.pin(&mut fake, "C:/a.png", None);
    assert_eq!(asked_to_hide(&fake), [false]);
    answer_list(&mut fake, &Listed { pins: vec![there(3, 1.0)], hidden: true });
    fake.command("toggle");
    assert_eq!(asked_to_hide(&fake), [false, true]);
}

#[test]
fn a_press_is_not_lost_when_the_windows_do_not_answer() {
    let desk = Desk::new();
    let mut fake = desk.without(PinWindowV1::NAME).state(state_of(&[3])).start();
    fake.command("toggle");
    let id = fake.calls().iter().find(|call| call.method == "list" && call.service == PinWindowV1::NAME).expect("list").id;
    fake.fail(id, "busy", "later");
    assert_eq!(asked_to_hide(&fake), [true]);
}

#[test]
fn the_first_beautify_after_a_rest_knows_the_scale_of_the_screen() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    fake.emit(PinWindowV1::events(), &PinEvent::Changed(there(1, 2.0)));
    let kept = fake.saved().expect("state").clone();

    let mut woken = desk.without(PinWindowV1::NAME).state(kept).start();
    desk.choose(&mut woken, "pin-1", "beautify");
    let steps = desk.image.runs().pop().expect("run").steps;
    assert!(matches!(&steps[1], Step::Padding(padding) if padding.left == 96), "{steps:?}");
}

#[test]
fn a_kept_picture_that_cannot_be_read_any_more_leaves_no_trace() {
    for (code, stays) in [(Failure::BAD_PARAMS, false), (Failure::NOT_FOUND, false), ("busy", true)] {
        let desk = Desk::new();
        let mut fake = desk.without(PinWindowV1::NAME).state(state_of(&[3])).start();
        answer_list(&mut fake, &Listed::default());
        let show = fake.calls().iter().find(|call| call.method == "show").expect("put back").id;
        fake.fail(show, code, "no picture");
        assert_eq!(fake.saved().map_or(1, |state| state["pins"].as_array().expect("pins").len()) == 1, stays, "{code}");
    }
}

#[test]
fn the_commands_come_without_keys() {
    let manifest = include_str!("../Cargo.toml");
    let from = manifest.find("commands = [").expect("commands");
    let commands = &manifest[from..from + manifest[from..].find("\n]").expect("end")];
    assert_eq!(commands.matches("{ id = ").count(), 3);
    assert!(!commands.contains("key"), "the old version had none either");
}

fn asked<'a>(fake: &'a Fake<Pins>, service: &str, method: &str) -> Vec<&'a Call> {
    fake.calls().iter().filter(|call| call.service == service && call.method == method).collect()
}

#[test]
fn a_second_turn_waits_for_the_first() {
    let desk = Desk::new();
    let mut fake = desk.without(ImageV1::NAME).state(state_of(&[3])).start();
    desk.choose(&mut fake, "pin-3", "right");
    desk.choose(&mut fake, "pin-3", "right");
    assert_eq!(asked(&fake, ImageV1::NAME, "run").len(), 1, "both would write the same file");
}

#[test]
fn a_copied_picture_is_let_go_once_it_is_pinned() {
    let desk = Desk::new();
    desk.clipboard.copy(Content { image: Some(Data::Blob(41)), ..Content::default() }, false);
    let mut fake = desk.without(BlobV1::NAME).start();
    fake.command("clipboard");
    assert_eq!(asked(&fake, BlobV1::NAME, "release")[0].body, json!({ "id": 41 }));
}
