mod desk;

use desk::{DAY_MS, Desk, NOW, act, area, entry, page};
use fuyu_contracts_plugins::commands::{Command, CommandsV1};
use fuyu_plugin::{Node, Plugin, Row};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_capture::pick::{Chosen, Fill, Level, Style, Then, Tool, What};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Bounds, Window};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, Output};
use fuyu_system_image::ocr::{Line, Paragraph, Recognized, Word};
use fuyu_system_input::clipboard::Data;
use fuyu_system_input::hotkey::{Hit, HotkeyV1};
use screenshot::{Act, Screenshot};
use serde_json::json;

fn text_of(text: &str) -> Recognized {
    Recognized { text: text.to_owned(), ..Recognized::default() }
}

fn words(line: &[&str]) -> Recognized {
    let words = line
        .iter()
        .enumerate()
        .map(|(n, text)| Word {
            text: (*text).to_owned(),
            bounds: fuyu_system_image::Rect { x: 10 + 100 * i32::try_from(n).unwrap_or(0), y: 10, width: 90, height: 20 },
        })
        .collect();
    let line = Line { words, ..Line::default() };
    Recognized { text: "x".to_owned(), paragraphs: vec![Paragraph { lines: vec![line], ..Paragraph::default() }], latin_missing: false }
}

fn window(name: &str, title: &str, own: bool) -> Window {
    let app = App { name: name.to_owned(), file: format!("{name}.exe"), path: format!("C:/apps/{name}.exe"), own };
    Window { id: 1, title: title.to_owned(), app: Some(app), pid: 9, bounds: Bounds::default(), minimized: false, maximized: false }
}

fn closed(desk: &Desk) -> bool {
    desk.pick.finishes().iter().any(|finish| finish.then == Then::Close)
}

fn notices(desk: &Desk) -> Vec<String> {
    desk.pick
        .finishes()
        .into_iter()
        .filter_map(|finish| match finish.then {
            Then::GoOn { notice } => Some(notice),
            Then::Close => None,
        })
        .collect()
}

#[test]
fn texts_match() {
    assert_texts(Screenshot::TEXT);
}

#[test]
fn a_region_opens_the_cover_with_tools_buttons_and_the_set_style() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("color", "007AFF").setting("level", "thick").setting("fill", "soft").start();
    fake.command("region");

    let open = desk.pick.opens().remove(0);
    assert!(!open.quick && open.guides && open.hints);
    assert_eq!(open.tools.len(), 12);
    assert_eq!(open.tools[0], Tool::Rect);
    let style = open.style.expect("style");
    assert_eq!((style.color, style.level, style.fill), (0x0000_7aff, Level::Thick, Fill::Soft));
    let buttons: Vec<_> = open.buttons.iter().map(|button| (button.id.as_str(), button.key.as_deref())).collect();
    assert_eq!(buttons, [("save", Some("ctrl-s")), ("text", None), ("translate", None), ("redact", None), ("long", None)]);
    assert_eq!(open.chosen, None);
}

#[test]
fn done_closes_the_cover_copies_and_keeps_it_in_the_history() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("region");
    desk.ocr.set_text(text_of("hello world"));
    desk.done(&mut fake);

    assert!(closed(&desk));
    let file = desk.saved_paths().remove(0);
    assert!(file.starts_with("history/Fuyu_2027-01-15_"), "{file}");
    assert!(file.ends_with(".png"));
    let copied = desk.clipboard.content();
    assert!(matches!(copied.image, Some(Data::Blob(_))));
    assert_eq!(copied.files, std::slice::from_ref(&file));
    assert_eq!(fake.banner("card").expect("card").title, "截图已复制");
    let history = &fake.saved().expect("state")["history"];
    assert_eq!(history[0]["width"], 640);
    assert_eq!(history[0]["text"], "hello world", "the history picture was read");
    assert!(matches!(desk.ocr.asked()[0].source, Source::Path(ref path) if *path == file));
}

#[test]
fn the_history_tells_the_size_of_the_picture_and_not_of_the_area() {
    let desk = Desk::new();
    desk.pixels(1280, 960);
    let mut fake = desk.start();
    for take in ["done", "save", "pin"] {
        fake.command("region");
        if take == "done" { desk.done(&mut fake) } else { desk.press(&mut fake, take) }
        let newest = &fake.saved().expect("state")["history"][0];
        assert_eq!((newest["width"].as_u64(), newest["height"].as_u64()), (Some(1280), Some(960)), "{take}");
    }
    let row = fake.rows(&page(), "history", 0, 1).remove(0);
    assert!(serde_json::to_string(&row).expect("a row").contains("1280×960"));
}

#[test]
fn without_history_nothing_is_kept_and_there_is_no_card() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("historyDays", 0).start();
    fake.command("region");
    desk.done(&mut fake);

    assert!(desk.saved_paths().is_empty());
    assert!(desk.clipboard.content().files.is_empty());
    assert!(fake.banner("card").is_none());
}

#[test]
fn save_writes_into_pictures_and_closes_only_then() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("region");
    desk.press(&mut fake, "save");

    let paths = desk.saved_paths();
    assert!(paths[0].starts_with("C:/Users/test/Pictures/浮屿截图/Fuyu_"), "{paths:?}");
    assert!(paths[1].starts_with("history/"));
    assert!(closed(&desk));
    let card = fake.banner("card").expect("card");
    assert_eq!(card.title, "截图已保存");
    fake.click(&fuyu_plugin::api::Surface::new(fuyu_plugin::api::Point::Banner, "card"), "打开文件夹");
    assert_eq!(desk.shell.opened(), ["C:/Users/test/Pictures/浮屿截图"]);
    assert!(desk.clipboard.content().image.is_none(), "saving does not copy");
}

#[test]
fn copy_and_save_after_selecting_does_both_without_a_toolbar() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("afterSelect", "both").setting("saveFormat", "jpeg").start();
    fake.command("region");
    let open = desk.pick.opens().remove(0);
    assert!(open.quick && open.tools.is_empty() && open.buttons.is_empty());
    desk.done(&mut fake);

    let run = desk.image.runs().remove(0);
    assert_eq!((run.format, run.quality), (Some(Format::Jpeg), Some(90)));
    assert!(matches!(&run.output, Output::File(file) if file.ends_with(".jpg")));
    assert!(matches!(desk.clipboard.content().image, Some(Data::Blob(_))));
}

#[test]
fn a_folder_that_is_not_a_full_path_keeps_the_cover_and_says_so() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("saveFolder", "shots/../up").start();
    fake.command("region");
    desk.press(&mut fake, "save");

    assert!(!closed(&desk));
    assert_eq!(notices(&desk), ["保存位置要写完整路径，不能带 .."]);
    assert!(desk.saved_paths().is_empty());
    assert_eq!(fake.saved().and_then(|state| state["history"].as_array().map(Vec::len)).unwrap_or_default(), 0);
}

#[test]
fn quick_copy_and_reading_text_finish_on_release() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("copy");
    assert!(desk.pick.opens()[0].quick);
    desk.done(&mut fake);

    fake.command("text");
    assert!(desk.pick.opens()[1].quick);
    desk.ocr.set_text(text_of("第一行\n第二行"));
    desk.done(&mut fake);
    assert_eq!(desk.clipboard.content().text, Some(Data::Inline("第一行\n第二行".to_owned())));
    let banner = fake.banner("card").expect("banner");
    assert_eq!((banner.title.as_str(), banner.body.as_str()), ("已复制识别的文字", "第一行"));

    fake.command("text");
    desk.ocr.set_text(Recognized::default());
    desk.done(&mut fake);
    assert_eq!(fake.banner("card").expect("banner").title, "截图里没有识别到文字");
}

#[test]
fn the_last_region_is_chosen_again_once_there_is_one() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("last");
    assert!(desk.pick.opens().is_empty());
    assert_eq!(fake.banner("card").expect("banner").title, "这块屏幕上还没有上次的区域");

    fake.command("region");
    desk.done(&mut fake);
    fake.command("last");
    assert_eq!(desk.pick.opens()[1].chosen, Some(Chosen::Area(area())));

    fake.command("fullscreen");
    assert_eq!(desk.pick.opens()[2].chosen, Some(Chosen::PointerDisplay));
}

#[test]
fn a_busy_screen_is_left_alone() {
    let desk = Desk::new();
    desk.pick.set_busy(true);
    let mut fake = desk.start();
    fake.command("region");
    assert!(fake.banner("card").is_none());
}

#[test]
fn a_missing_screen_recording_permission_is_named() {
    let said = [
        ("zh", "截图需要「屏幕录制」权限", "在「系统设置 → 隐私与安全性」里给浮屿打开，打开后可能要重开浮屿才生效。"),
        ("en", "Screen Recording permission needed", "Turn it on for Fuyu in System Settings > Privacy & Security. You may have to restart Fuyu for it to work."),
    ];
    for (locale, title, body) in said {
        let desk = Desk::new();
        let mut fake = desk.without_pick().locale(locale).system("macos").start();
        fake.command("region");
        let open = fake.calls()[0].id;
        fake.fail(open, "os-permission", "screen recording is not allowed");
        let card = fake.banner("card").expect("a notice");
        assert_eq!((card.title.as_str(), card.body.as_str()), (title, body));

        fake.command("region");
        let open = fake.calls()[0].id;
        fake.fail(open, "failed", "the screen is locked");
        let card = fake.banner("card").expect("a notice");
        assert!(card.title != title && card.body.is_empty());
    }
}

#[test]
fn hiding_secrets_covers_the_words_or_says_there_are_none() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("region");
    desk.ocr.set_text(words(&["password:", "hunter2222", "ok"]));
    desk.press(&mut fake, "redact");

    let redaction = desk.pick.redactions().remove(0);
    assert_eq!(redaction.areas.len(), 1);
    let covered = redaction.areas[0];
    assert_eq!((covered.x, covered.y, covered.width, covered.height), (108, 8, 94, 24));
    assert!(!closed(&desk));

    desk.ocr.set_text(words(&["nothing", "here"]));
    desk.press(&mut fake, "redact");
    assert_eq!(desk.pick.redactions().len(), 1);
    assert_eq!(notices(&desk), ["没有找到要打码的内容"]);
}

#[test]
fn the_colour_is_copied_and_the_cover_stays() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("region");
    desk.tell(&mut fake, What::Color { color: "#336699".to_owned() });
    assert_eq!(desk.clipboard.content().text, Some(Data::Inline("#336699".to_owned())));
    assert_eq!(notices(&desk), ["已复制 #336699"]);
}

#[test]
fn a_delayed_capture_counts_down_and_a_second_press_cancels() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("delaySeconds", 5).start();
    fake.command("delayed");
    assert_eq!(desk.timer.set_ids(), ["delay"]);
    assert!(fake.trail("delay").is_some());

    fake.command("delayed");
    assert!(desk.timer.set_ids().is_empty());
    assert!(fake.trail("delay").is_none());

    fake.command("delayed");
    let due = Due { id: "delay".to_owned(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &due);
    assert!(fake.trail("delay").is_none());
    assert_eq!(desk.pick.opens().len(), 1);
}

#[test]
fn print_screen_is_taken_only_when_wanted() {
    let desk = Desk::new();
    let mut fake = desk.start();
    assert!(desk.hotkey.held().is_empty());
    let mut fake_on = desk.fake().setting("printScreen", true).start();
    assert_eq!(desk.hotkey.held()[0].accelerator, "PrintScreen");
    fake_on.emit(HotkeyV1::pressed(), &Hit { id: "printscreen".to_owned() });
    assert_eq!(desk.pick.opens().len(), 1);
    fake.command("region");
    assert_eq!(desk.pick.opens().len(), 2);
}

#[test]
fn the_history_keeps_a_hundred_and_only_the_chosen_days() {
    let desk = Desk::new();
    let entries: Vec<_> = (0..105)
        .map(|n| entry(&format!("{n}.png"), NOW - if n < 101 { n } else { 8 * DAY_MS }, Some("")))
        .collect();
    for n in 0..105 {
        desk.fs.put(&format!("data/test-plugin/history/{n}.png"), desk::PICTURE);
    }
    let fake = desk.fake().state(json!({ "history": entries })).start();
    assert_eq!(fake.saved().expect("state")["history"].as_array().map(Vec::len), Some(100));
    assert!(desk.fs.file("data/test-plugin/history/99.png").is_some());
    assert!(desk.fs.file("data/test-plugin/history/100.png").is_none());
    assert!(desk.fs.file("data/test-plugin/history/104.png").is_none());
}

#[test]
fn the_history_page_searches_copies_and_deletes() {
    let desk = Desk::new();
    desk.fs.put("data/test-plugin/history/a.png", desk::PICTURE);
    desk.fs.put("data/test-plugin/history/b.png", desk::PICTURE);
    let entries = [entry("a.png", NOW - 1_000, Some("Invoice ４２")), entry("b.png", NOW - DAY_MS, Some("cat"))];
    let mut fake = desk.fake().state(json!({ "history": entries })).start();

    let rows = fake.rows(&page(), "history", 0, 10);
    assert_eq!(rows.len(), 2);
    let drawn = serde_json::to_string(&rows[0].lead).expect("a picture");
    assert!(drawn.contains("\"data:history/a.png\""), "{drawn}");
    assert!(rows[0].files.len() == 1 && rows[0].files[0].ends_with("history/a.png"), "{:?}", rows[0].files);
    fake.type_into(&page(), "search", "invoice42");
    let found: Vec<_> = fake.rows(&page(), "history", 0, 10).into_iter().map(|row| row.id).collect();
    assert_eq!(found, ["a.png"]);
    fake.type_into(&page(), "search", "nothing");
    assert!(fake.texts(&page()).iter().any(|text| text == "没有截图里有「nothing」"));
    fake.type_into(&page(), "search", "");

    fake.tap(&page(), "a.png");
    assert_eq!(desk.clipboard.content().files, ["history/a.png"]);

    act(&mut fake, &Act::Delete("a.png".to_owned()));
    assert!(desk.fs.file("data/test-plugin/history/a.png").is_none());
    assert_eq!(fake.rows(&page(), "history", 0, 10).len(), 1);

    desk.fs.put("data/test-plugin/history/b.png", desk::PICTURE);
    act(&mut fake, &Act::Forget);
    assert!(desk.fs.file("data/test-plugin/history/b.png").is_none());
    assert!(fake.rows(&page(), "history", 0, 10).is_empty());
}

#[test]
fn a_picture_that_is_gone_leaves_the_history() {
    let desk = Desk::new();
    let entries = [entry("gone.png", NOW, Some(""))];
    let mut fake = desk.fake().state(json!({ "history": entries })).start();
    fake.tap(&page(), "gone.png");
    assert_eq!(fake.banner("card").expect("banner").title, "历史里的这张已经不在了");
    assert!(fake.rows(&page(), "history", 0, 10).is_empty());
}

#[test]
fn a_file_name_can_carry_the_program_and_title_that_were_in_front() {
    let desk = Desk::new();
    desk.windows.set_windows(vec![window("Code", "main.rs - fuyu", false)]);
    let mut fake = desk.fake().setting("fileName", "{app} {title}").start();
    fake.command("region");
    desk.windows.set_windows(vec![window("Fuyu", "cover", true)]);
    desk.press(&mut fake, "save");
    assert_eq!(desk.saved_paths()[0], "C:/Users/test/Pictures/浮屿截图/Code main.rs - fuyu.png");
    assert_eq!(desk.saved_paths()[1], "history/Code main.rs - fuyu.png");

    fake.command("region");
    desk.done(&mut fake);
    assert!(desk.saved_paths()[2].starts_with("history/Fuyu_"), "Fuyu itself is not a source");
}

#[test]
fn the_style_chosen_on_the_cover_is_offered_next_time_until_the_setting_changes() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("region");
    let chosen = Style { color: 0x0034_c759, level: Level::Thick, fill: Fill::Solid, boxed: true };
    desk.tell(&mut fake, What::Styled { style: chosen });
    desk.done(&mut fake);
    fake.command("region");
    assert_eq!(desk.pick.opens()[1].style, Some(chosen));
    desk.done(&mut fake);

    let state = fake.saved().expect("state");
    let mut again = desk.fake().state(state.clone()).setting("level", "thin").start();
    again.command("region");
    assert_eq!(desk.pick.opens()[2].style, Some(Style { level: Level::Thin, ..chosen }));
}

fn bound(plugin: &str, id: &str, key: Option<&str>) -> Command {
    Command { plugin: plugin.to_owned(), id: id.to_owned(), key: key.map(str::to_owned), ..Command::default() }
}

fn says(fake: &mut Fake<Screenshot>, words: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text == words)
}

#[test]
fn an_empty_page_names_the_key_that_takes_a_picture_now() {
    let desk = Desk::new();
    let region = |key| [bound("@a/other", "region", Some("F1")), bound("@fuyu/screenshot", "copy", Some("F2")), bound("@fuyu/screenshot", "region", key)];
    desk.commands.set_commands(region(Some("Ctrl+Alt+Shift+1")).to_vec());
    let mut fake = desk.start();
    fake.show(&page());
    assert!(says(&mut fake, "按 Ctrl+Alt+Shift+1 框选一张"));

    desk.commands.set_commands(region(Some("F8")).to_vec());
    fake.emit(CommandsV1::changed(), &());
    assert!(says(&mut fake, "按 F8 框选一张"));

    desk.commands.set_commands(region(None).to_vec());
    fake.emit(CommandsV1::changed(), &());
    assert!(says(&mut fake, "点「截图」框选一张"));
}

#[test]
fn an_empty_page_names_the_key_in_english_too() {
    let desk = Desk::new();
    desk.commands.set_commands(vec![bound("@fuyu/screenshot", "region", Some("Ctrl+Shift+1"))]);
    let mut fake = desk.fake().locale("en").start();
    fake.show(&page());
    assert!(says(&mut fake, "Press Ctrl+Shift+1 to capture one"));

    let mut mac = desk.fake().system("macos").start();
    mac.show(&page());
    assert!(says(&mut mac, "按 ⌃⇧1 框选一张"));
}

fn card_row(fake: &Fake<Screenshot>) -> Row {
    let card = fake.banner("card").expect("card");
    let Some(Node::List(mut list)) = card.content.map(|content| *content) else { panic!("the card has no picture") };
    list.rows.remove(0)
}

#[test]
fn the_card_shows_the_picture_and_goes_when_it_is_dragged_out() {
    let desk = Desk::new();
    let mut fake = desk.fake().data_dir("C:\\data\\screenshot").start();
    fake.command("region");
    desk.done(&mut fake);

    let file = desk.saved_paths().remove(0);
    let row = card_row(&fake);
    let Some(Node::Image(shown)) = row.lead.map(|lead| *lead) else { panic!("no thumbnail") };
    assert!(shown.asset.starts_with("data:history/Fuyu_") && file.ends_with(&shown.asset["data:".len()..]), "{} {file}", shown.asset);
    assert_eq!(row.files, [format!("C:/data/screenshot/{}", &shown.asset["data:".len()..])]);
    act(&mut fake, &Act::CardDragged);
    assert!(fake.banner("card").is_none());
}

#[test]
fn a_saved_picture_outside_the_history_can_still_be_dragged_out() {
    let desk = Desk::new();
    let mut fake = desk.fake().data_dir("C:/data/screenshot").setting("historyDays", 0).start();
    fake.command("region");
    desk.press(&mut fake, "save");

    let row = card_row(&fake);
    assert!(matches!(row.lead.as_deref(), Some(Node::Icon(_))));
    assert!(row.files[0].starts_with("C:/Users/test/Pictures/浮屿截图/Fuyu_"), "{:?}", row.files);
}

#[test]
fn a_saved_picture_that_is_in_the_history_too_shows_the_one_of_the_history() {
    let desk = Desk::new();
    let mut fake = desk.fake().data_dir("C:/data/screenshot").start();
    fake.command("region");
    desk.press(&mut fake, "save");

    assert_eq!(fake.banner("card").expect("card").title, "截图已保存");
    let row = card_row(&fake);
    assert!(matches!(row.lead.as_deref(), Some(Node::Image(_))));
    assert!(row.files[0].starts_with("C:/data/screenshot/history/Fuyu_"), "{:?}", row.files);
}
