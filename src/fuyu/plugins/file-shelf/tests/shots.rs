mod support;

use file_shelf::item::Item;
use file_shelf::shots::{PLUGIN_ID, SHOT_ACTION, SHOTS, numbered_shot, own_shot, unheld};
use file_shelf::widget::{WIDGET, WIDGET_LIST};
use file_shelf::{COUNT, FileShelf, LIST};
use fuyu_contracts_capture::actions::{Picture, Place, Ran, Run, ScreenshotActionsV1};
use fuyu_plugin::api::Contract;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::fs::{self, FsV1, Kind, Listing, Stat, Status};
use fuyu_system_image::Error as ImageError;
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, Info, Output};
use serde_json::json;

use support::{START, World, drop_in, id_of, page, titles};

const DAY: u64 = 24 * 60 * 60 * 1_000;

fn shot_run(seq: u64, plugin: &str, action: &str, path: &str) -> Run {
    Run {
        run: seq,
        plugin: plugin.to_owned(),
        action: action.to_owned(),
        place: Place::Card,
        picture: Picture {
            path: path.to_owned(),
            width: 1920,
            height: 1080,
            ..Picture::default()
        },
    }
}

fn press(fake: &mut Fake<FileShelf>, seq: u64, path: &str) {
    fake.emit(ScreenshotActionsV1::run(), &shot_run(seq, PLUGIN_ID, SHOT_ACTION, path));
    fake.pass(1);
}

fn choose(fake: &mut Fake<FileShelf>, names: &[&str], item: &str) {
    let ids: Vec<String> = names.iter().map(|name| id_of(fake, name)).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    fake.pick_row(&page(), LIST, &ids, item);
}

#[test]
fn registers_the_button_on_start_when_wanted_and_after_language_changes() {
    let world = World::default();
    world.shots.set_off(true);
    let mut fake = world.fake().start();
    assert!(world.shots.actions().is_empty());

    world.shots.set_off(false);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    let actions = world.shots.actions();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].id, "shelf");
    assert_eq!(actions[0].title, "放进文件中转");
    assert_eq!(actions[0].order, 20);
    assert_eq!(actions[0].places, [Place::Card, Place::History]);
    assert!(!actions[0].icon.is_empty());

    let saved = fake.stop();
    let _en = world.fake().locale("en").state(saved).start();
    let actions = world.shots.actions();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].title, "Put on the shelf");
}

#[test]
fn copies_the_screenshot_puts_it_on_the_shelf_and_numbers_collisions_with_underscore_two() {
    let world = World::with(&["C:/cap/capture.png", "D:/other/capture.png", "E:/third/capture.png"]);
    let mut fake = world.fake().start();

    fake.emit(ScreenshotActionsV1::run(), &shot_run(1, "@someone/else", SHOT_ACTION, "C:/cap/capture.png"));
    fake.emit(ScreenshotActionsV1::run(), &shot_run(2, PLUGIN_ID, "other", "C:/cap/capture.png"));
    assert!(world.shots.reports().is_empty());
    assert!(fake.plugin().shelf.lock().items.is_empty());

    press(&mut fake, 10, "C:/cap/capture.png");
    world.fs.put("data/test-plugin/shots/capture.png", "copy-1");
    assert_eq!(
        world.shots.reports(),
        [Ran { run: 10, problem: None, message: "已放进文件中转".to_owned() }]
    );
    let runs = world.image.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].source, Source::Path("C:/cap/capture.png".to_owned()));
    assert!(runs[0].steps.is_empty());
    assert_eq!(runs[0].output, Output::File("shots/capture.png".to_owned()));
    assert_eq!(fake.trail(COUNT).unwrap().text, "1");

    press(&mut fake, 11, "D:/other/capture.png");
    world.fs.put("data/test-plugin/shots/capture_2.png", "copy-2");
    press(&mut fake, 12, "E:/third/capture.png");
    world.fs.put("data/test-plugin/shots/capture_3.png", "copy-3");

    fake.show(&page());
    assert_eq!(titles(&mut fake), ["capture_3.png", "capture_2.png", "capture.png"]);
    assert_eq!(numbered_shot("Shot.PNG", 1), "Shot.PNG");
    assert_eq!(numbered_shot("Shot.PNG", 2), "Shot_2.PNG");
    assert_eq!(numbered_shot("noext", 2), "noext_2");
}

#[test]
fn pressing_again_for_the_same_screenshot_moves_it_up_and_keeps_its_pin() {
    let world = World::with(&["C:/cap/one.png", "C:/cap/two.png", "c:/cap/ONE.png"]);
    let mut fake = world.fake().start();
    press(&mut fake, 1, "C:/cap/one.png");
    world.fs.put("data/test-plugin/shots/one.png", "copy-one");
    press(&mut fake, 2, "C:/cap/two.png");
    world.fs.put("data/test-plugin/shots/two.png", "copy-two");

    fake.show(&page());
    assert_eq!(titles(&mut fake), ["two.png", "one.png"]);
    choose(&mut fake, &["one.png"], "置顶");
    assert_eq!(titles(&mut fake), ["one.png", "two.png"]);
    choose(&mut fake, &["two.png"], "置顶");
    assert_eq!(titles(&mut fake), ["two.png", "one.png"]);

    press(&mut fake, 3, "c:\\cap\\ONE.png");
    assert_eq!(titles(&mut fake), ["one.png", "two.png"]);
    assert!(fake.plugin().shelf.lock().items[0].pinned);
    assert_eq!(fake.plugin().shelf.lock().items.len(), 2);
}

#[test]
fn own_copies_wait_for_undo_before_deletion_and_sweep_cleans_orphans() {
    let world = World::with(&[
        "C:/cap/a.png",
        "C:/cap/b.png",
        "data/test-plugin/shots/orphan.png",
    ]);
    let mut fake = world.fake().start();
    assert!(world.fs.file("data/test-plugin/shots/orphan.png").is_none());

    press(&mut fake, 1, "C:/cap/a.png");
    world.fs.put("data/test-plugin/shots/a.png", "copied-a");
    press(&mut fake, 2, "C:/cap/b.png");
    world.fs.put("data/test-plugin/shots/b.png", "copied-b");
    fake.show(&page());

    choose(&mut fake, &["a.png"], "拿掉（不删文件）");
    assert!(world.fs.file("data/test-plugin/shots/a.png").is_some());
    fake.undo(&page(), "removed-1");
    assert!(world.fs.file("data/test-plugin/shots/a.png").is_some());
    assert_eq!(titles(&mut fake), ["b.png", "a.png"]);

    choose(&mut fake, &["a.png"], "拿掉（不删文件）");
    assert!(world.fs.file("data/test-plugin/shots/a.png").is_some());
    fake.expire(&page(), "removed-2");
    assert!(world.fs.file("data/test-plugin/shots/a.png").is_none());
    assert!(world.fs.file("C:/cap/a.png").is_some());

    fake.click(&page(), "清空");
    fake.click(&page(), "确认清空（不删文件）");
    assert!(world.fs.file("data/test-plugin/shots/b.png").is_some());
    fake.expire(&page(), "removed-3");
    assert!(world.fs.file("data/test-plugin/shots/b.png").is_none());
}

#[test]
fn dragging_out_evicting_and_auto_cleaning_delete_own_copies_at_the_right_time() {
    let world = World::with(&["C:/cap/drag.png", "C:/cap/old.png"]);
    let mut fake = world.fake().setting("autoCleanupDays", 1).start();
    press(&mut fake, 1, "C:/cap/old.png");
    world.fs.put("data/test-plugin/shots/old.png", "copied-old");

    let widget = Surface::new(Point::Widget, WIDGET);
    fake.show(&widget);
    press(&mut fake, 2, "C:/cap/drag.png");
    world.fs.put("data/test-plugin/shots/drag.png", "copied-drag");
    let drag_id = id_of(&fake, "drag.png");
    fake.drag_out(&widget, WIDGET_LIST, &[&drag_id]);
    assert!(world.fs.file("data/test-plugin/shots/drag.png").is_some());

    fake.pass(10_000);
    fake.emit(TimerV1::due(), &Due { id: "undo".to_owned(), seq: 1, due_ms: 0, fired_ms: 0, missed: false });
    assert!(world.fs.file("data/test-plugin/shots/drag.png").is_none());

    let saved = fake.stop();
    let _later = world.fake().setting("autoCleanupDays", 1).state(saved).at(START + DAY + 5).start();
    assert!(world.fs.file("data/test-plugin/shots/old.png").is_none());

    let mut files: Vec<String> = (0..20).map(|at| format!("C:/bulk/{at}.txt")).collect();
    files.push("C:/cap/evict.png".to_owned());
    let refs: Vec<&str> = files.iter().map(String::as_str).collect();
    let world2 = World::with(&refs);
    let mut fake2 = world2.fake().setting("maxItems", 20).start();
    press(&mut fake2, 1, "C:/cap/evict.png");
    world2.fs.put("data/test-plugin/shots/evict.png", "copied-evict");
    fake2.pass(10);
    let bulk: Vec<&str> = files[..20].iter().map(String::as_str).collect();
    drop_in(&mut fake2, &bulk);
    assert!(world2.fs.file("data/test-plugin/shots/evict.png").is_none());
}

#[test]
fn a_copy_dragged_out_and_put_back_is_kept_when_the_time_for_undoing_is_over() {
    let item = |path: &str| Item { path: path.to_owned(), ..Item::default() };
    let gone = [item("C:/data/plugin/shots/back.png"), item("C:/data/plugin/shots/away.png"), item("C:/cap/user.png")];
    let held = [item("C:/data/plugin/shots/BACK.png")];
    assert_eq!(unheld(&gone, &held, "C:/data/plugin"), ["shots/away.png"]);
    assert_eq!(unheld(&gone, &[], "C:/data/plugin"), ["shots/back.png", "shots/away.png"]);
}

#[test]
fn user_files_on_the_shelf_are_never_deleted() {
    let user_paths = [
        "C:/Users/demo/Desktop/important.png",
        "C:/shots/not-ours.png",
        "/Users/demo/shots/mac-user.png",
    ];
    let mut all: Vec<String> = user_paths.iter().map(|p| (*p).to_owned()).collect();
    for at in 0..20 {
        all.push(format!("C:/extra/{at}.txt"));
    }
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let world = World::with(&refs);
    let mut fake = world.fake().setting("maxItems", 20).setting("autoCleanupDays", 1).start();
    fake.show(&page());
    drop_in(&mut fake, &user_paths);

    choose(&mut fake, &["important.png"], "拿掉（不删文件）");
    fake.expire(&page(), "removed-1");

    let not_ours = id_of(&fake, "not-ours.png");
    fake.drag_out(&page(), LIST, &[&not_ours]);
    fake.expire(&page(), "removed-2");

    fake.pass(10);
    let extra: Vec<&str> = all[3..].iter().map(String::as_str).collect();
    drop_in(&mut fake, &extra);

    fake.click(&page(), "清空");
    fake.click(&page(), "确认清空（不删文件）");
    fake.expire(&page(), "removed-3");

    for path in user_paths {
        assert_eq!(world.fs.file(path).as_deref(), Some(&b"12345"[..]), "{path} must stay untouched");
    }
    assert!(world.fs.trashed().is_empty());

    assert_eq!(own_shot("C:/data/plugin/shots/a.png", "C:/data/plugin"), Some(format!("{SHOTS}/a.png")));
    assert_eq!(own_shot("C:/Users/demo/shots/a.png", "C:/data/plugin"), None);
    assert_eq!(own_shot("C:/data/plugin/shots/../a.png", "C:/data/plugin"), None);
    assert_eq!(own_shot("C:/data/plugin/shots/sub/a.png", "C:/data/plugin"), None);
    assert_eq!(own_shot("C:/shots/a.png", ""), None);
    assert_eq!(own_shot("shots/../a.png", ""), None);
}

#[test]
fn failures_and_large_pictures_report_cleanly_in_both_languages() {
    for (locale, missing_word, failed_word, done_word) in [
        ("zh-CN", "找不到", "再试一次", "已放进文件中转"),
        ("en", "could not be found", "try again", "Put on the shelf"),
    ] {
        let world = World::with(&["C:/cap/five-mb.png"]);
        world.image.set_info(Info {
            width: 3840,
            height: 2160,
            format: Format::Png,
            size: 5 * 1024 * 1024,
        });
        let mut fake = world.fake().locale(locale).start();

        press(&mut fake, 1, "C:/cap/gone.png");
        let first = &world.shots.reports()[0];
        assert!(first.message.is_empty());
        assert!(first.problem.as_deref().unwrap().contains(missing_word), "{first:?}");

        world.image.set_failure(Some(ImageError::failed("disk full")));
        press(&mut fake, 2, "C:/cap/five-mb.png");
        let second = &world.shots.reports()[1];
        assert!(second.message.is_empty());
        assert!(second.problem.as_deref().unwrap().contains(failed_word), "{second:?}");

        world.image.set_failure(None);
        press(&mut fake, 3, "C:/cap/five-mb.png");
        let third = &world.shots.reports()[2];
        assert_eq!(third.problem, None);
        assert_eq!(third.message, done_word);
    }
}

#[test]
fn waking_from_sleep_on_a_button_press_before_sweep_finishes_does_not_lose_it() {
    let world = World::default();
    let saved = json!({ "imported": true, "shelf": { "items": [{ "id": "f0", "path": "C:/kept.txt" }] } });
    let mut fake = world.without_fs().state(saved).start();

    fake.emit(ScreenshotActionsV1::run(), &shot_run(77, PLUGIN_ID, SHOT_ACTION, "C:/cap/woke.png"));
    assert!(world.shots.reports().is_empty());

    for _ in 0..20 {
        let next = fake.calls().iter().find(|call| call.service == FsV1::NAME).cloned();
        let Some(call) = next else { break };
        match call.method.as_str() {
            "create_dir" => fake.reply(call.id, &()),
            "list" => fake.reply(call.id, &Listing::default()),
            "stat" => {
                let asked = serde_json::from_value::<Stat>(call.body).unwrap();
                let statuses: Vec<Status> = asked
                    .paths
                    .iter()
                    .map(|p| {
                        let state = if p.starts_with("shots/") { fs::State::Missing } else { fs::State::Present };
                        Status { state, kind: Some(Kind::File), link: false, size: 42, modified_ms: None, others_can_write: None, real: None, remote: false }
                    })
                    .collect();
                fake.reply(call.id, &statuses);
            }
            other => panic!("unexpected fs call: {other}"),
        }
    }

    assert_eq!(
        world.shots.reports(),
        [Ran { run: 77, problem: None, message: "已放进文件中转".to_owned() }]
    );
    assert_eq!(fake.plugin().shelf.lock().items.len(), 2);
    assert_eq!(fake.plugin().shelf.lock().items[0].path, "shots/woke.png");
}
