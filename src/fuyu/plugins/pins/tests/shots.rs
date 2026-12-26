mod desk;

use desk::{Desk, PICTURE};
use fuyu_contracts_capture::actions::{Picture, Place, Ran, Run, ScreenshotActionsV1};
use fuyu_contracts_capture::screenshots::{Take, Then};
use fuyu_plugin::Failure;
use fuyu_plugin::fake::Fake;
use fuyu_system_capture::screen::{Display, Point, Rect};
use fuyu_system_image::image::{Output, Step};
use fuyu_system_image::{Error, Source};
use pins::Pins;
use pins::shots::{BEAUTIFY, PIN, PLUGIN};

const SHOT: &str = "C:/shots/a.png";

fn press(fake: &mut Fake<Pins>, run: u64, plugin: &str, action: &str, at: Option<Point>) {
    let picture = Picture { path: SHOT.to_owned(), width: 640, height: 480, at, ..Picture::default() };
    let run = Run { run, plugin: plugin.to_owned(), action: action.to_owned(), place: Place::Toolbar, picture };
    fake.emit(ScreenshotActionsV1::run(), &run);
}

fn went(run: u64) -> Ran {
    Ran { run, ..Ran::default() }
}

fn display(id: &str, x: i32, scale: f32) -> Display {
    let bounds = Rect { x, y: 0, width: 1920, height: 1080 };
    Display { id: id.to_owned(), bounds, work_area: bounds, scale, primary: x == 0 }
}

fn padding(desk: &Desk) -> u32 {
    let run = desk.image.runs().pop().expect("run");
    let pad = run.steps.iter().find_map(|step| if let Step::Padding(padding) = step { Some(padding.left) } else { None });
    pad.expect("padding")
}

#[test]
fn the_buttons_are_there_from_the_start_when_asked_for_and_in_the_language_of_the_user() {
    let desk = Desk::new();
    desk.buttons.set_off(true);
    let mut fake = desk.start();
    assert!(desk.buttons.actions().is_empty());
    assert!(fake.banner("notice").is_none());

    desk.buttons.set_off(false);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    let actions = desk.buttons.actions();
    let told: Vec<_> = actions.iter().map(|one| (one.id.as_str(), one.title.as_str(), one.order, one.key.as_str())).collect();
    assert_eq!(told, [("pin", "贴住", 10, "t"), ("beautify", "美化", 60, "")]);
    assert!(actions.iter().all(|one| one.places == [Place::Toolbar, Place::Card, Place::History]));

    let _english = desk.fake().locale("en").start();
    let titles: Vec<_> = desk.buttons.actions().into_iter().map(|one| one.title).collect();
    assert_eq!(titles, ["Pin", "Beautify"]);
}

#[test]
fn a_screenshot_is_pinned_where_it_was_taken() {
    let desk = Desk::new();
    let mut fake = desk.start();
    press(&mut fake, 3, PLUGIN, PIN, Some(Point { x: 7, y: 8 }));
    assert_eq!(desk.image.runs()[0].source, Source::Path(SHOT.to_owned()));
    let shown = desk.windows.pin("pin-1").expect("window");
    assert_eq!((shown.path.as_str(), shown.shown.at), ("pins/pin-1-0.png", Point { x: 7, y: 8 }));
    assert_eq!(desk.buttons.reports(), [went(3)]);

    press(&mut fake, 4, PLUGIN, PIN, None);
    press(&mut fake, 5, PLUGIN, PIN, None);
    assert_eq!(desk.windows.pins().len(), 3);
    assert_eq!(desk.buttons.reports(), [went(3), went(4), went(5)]);
}

#[test]
fn buttons_of_others_are_left_alone() {
    let desk = Desk::new();
    let mut fake = desk.start();
    press(&mut fake, 1, "@fuyu/file-shelf", PIN, None);
    press(&mut fake, 2, PLUGIN, "something-else", None);
    assert!(desk.image.runs().is_empty());
    assert!(desk.buttons.reports().is_empty());
}

#[test]
fn a_beautified_screenshot_goes_back_as_a_new_one_and_leaves_no_file() {
    let desk = Desk::new();
    desk.screen.set_displays(vec![display("a", 0, 1.0), display("b", 1920, 2.0)]);
    let mut fake = desk.start();
    desk.file("beautified/1.png");
    press(&mut fake, 5, PLUGIN, BEAUTIFY, Some(Point { x: 2000, y: 8 }));
    let run = desk.image.runs().pop().expect("run");
    assert_eq!(run.source, Source::Path(SHOT.to_owned()));
    assert_eq!(run.output, Output::File("beautified/1.png".to_owned()));
    assert_eq!(padding(&desk), 96);
    assert_eq!(desk.shots.taken(), [Take { path: "beautified/1.png".to_owned(), then: Then::Copy }]);
    assert!(!desk.has("beautified/1.png"));
    assert_eq!(desk.buttons.reports(), [went(5)]);
    assert!(desk.windows.pins().is_empty());

    press(&mut fake, 6, PLUGIN, BEAUTIFY, Some(Point { x: 1919, y: 8 }));
    assert_eq!(padding(&desk), 48);
    press(&mut fake, 7, PLUGIN, BEAUTIFY, None);
    assert_eq!(padding(&desk), 48);
}

#[test]
fn what_went_wrong_is_told_in_both_languages() {
    for (locale, gone, pin, beautify) in [
        ("zh", "找不到这张截图", "这张截图贴不了，请再试一次", "没美化成，请再试一次"),
        (
            "en",
            "The screenshot could not be found",
            "The screenshot could not be pinned, please try again",
            "The screenshot could not be beautified, please try again",
        ),
    ] {
        let desk = Desk::new();
        let mut fake = desk.fake().locale(locale).start();
        let last = || desk.buttons.reports().pop().and_then(|ran| ran.problem);
        desk.image.set_failure(Some(Error::not_found("gone")));
        press(&mut fake, 1, PLUGIN, PIN, None);
        assert_eq!(last().as_deref(), Some(gone));
        desk.image.set_failure(Some(Error::unsupported("broken")));
        press(&mut fake, 2, PLUGIN, PIN, None);
        assert_eq!(last().as_deref(), Some(pin));
        assert!(desk.windows.pins().is_empty());

        desk.image.set_failure(None);
        desk.shots.set_failure(Some(Failure::new("io", "the disk is full")));
        desk.fs.put("data/test-plugin/beautified/3.png", PICTURE);
        press(&mut fake, 3, PLUGIN, BEAUTIFY, None);
        assert_eq!(last().as_deref(), Some(beautify));
        assert!(!desk.has("beautified/3.png"));
    }
}
