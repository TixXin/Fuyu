mod support;

use std::collections::BTreeMap;

use file_shelf::shelf::Shared;
use file_shelf::{Act, COUNT, FileShelf, LIST, SEARCH, serve};
use fuyu_contracts_clipboard::shelf::{Add, Entry, FileShelfV1, MAX_PATHS, State};
use fuyu_plugin::api::{Contract, Inbound, UserAct, raw};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action, IconSource, Node, Tone};
use fuyu_plugin::{Failure, Plugin, Point, Row, Surface};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::fs::{self, FsV1, Kind, Stat, Status};
use fuyu_system_image::image::{Format, Info, Output};
use fuyu_system_input::clipboard::Data;
use serde_json::json;

use support::{START, World, all_rows, drop_in, id_of, page, says, titles};

const DAY: u64 = 24 * 60 * 60 * 1_000;

#[test]
fn the_page_says_it_takes_files_dragged_onto_the_island() {
    let page = include_str!("../Cargo.toml").lines().find(|line| line.contains("island.page/v2")).unwrap();
    assert!(page.contains("takes_files = true"), "{page}");
}

fn row_of(fake: &mut Fake<FileShelf>, name: &str) -> Row {
    let id = id_of(fake, name);
    all_rows(fake).into_iter().find(|row| row.id == id).unwrap()
}

fn choose(fake: &mut Fake<FileShelf>, names: &[&str], item: &str) {
    let ids: Vec<String> = names.iter().map(|name| id_of(fake, name)).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    fake.pick_row(&page(), LIST, &ids, item);
}

#[test]
fn an_empty_page_takes_files_and_both_languages_say_the_same() {
    assert_texts(FileShelf::TEXT);
    let world = World::with(&["C:/a.txt"]);
    let mut fake = world.fake().start();
    fake.show(&page());
    says(&mut fake, "把文件拖到这里暂存");
    drop_in(&mut fake, &["C:\\a.txt"]);
    assert_eq!(titles(&mut fake), ["a.txt"]);
    assert_eq!(row_of(&mut fake, "a.txt").files, ["C:/a.txt"]);
    assert!(world.fs.file("C:/a.txt").is_some());
}

#[test]
fn newest_first_and_a_known_file_moves_up_with_a_word() {
    let world = World::with(&["C:/a.txt", "C:/b.txt"]);
    let mut fake = world.holding(&["C:/a.txt", "C:/b.txt"]);
    fake.type_into(&page(), file_shelf::SEARCH, "b");
    assert_eq!(titles(&mut fake), ["b.txt"]);
    drop_in(&mut fake, &["C:\\a.txt"]);
    assert_eq!(titles(&mut fake).len(), 2, "a drop clears the search");
    says(&mut fake, "已在列表中");
}

#[test]
fn what_is_not_there_is_left_out_and_counted() {
    let world = World::with(&["C:/a.txt"]);
    let mut fake = world.holding(&[]);
    drop_in(&mut fake, &["C:/a.txt", "C:/no.txt", "relative.txt"]);
    assert_eq!(titles(&mut fake), ["a.txt"]);
    says(&mut fake, "有 2 个找不到");
}

#[test]
fn more_than_twenty_come_in_at_once_but_never_more_than_the_cap() {
    let files: Vec<String> = (0..230).map(|at| format!("C:/f/{at}.txt")).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let world = World::with(&files);
    let mut fake = world.fake().setting("maxItems", 30).start();
    fake.show(&page());
    drop_in(&mut fake, &files);
    assert_eq!(titles(&mut fake).len(), 30);
    assert_eq!(titles(&mut fake)[0], "0.txt");
    says(&mut fake, "去掉了最早的 200 个");
}

#[test]
fn the_shelf_outlives_a_restart() {
    let world = World::with(&["C:/a.txt", "C:/b.txt"]);
    let mut fake = world.holding(&["C:/a.txt", "C:/b.txt"]);
    choose(&mut fake, &["a.txt"], "置顶");
    let id = id_of(&fake, "a.txt");
    fake.rename(&page(), LIST, &id, " 合同 ");
    fake.click(&page(), "改成网格");
    fake.rename(&page(), LIST, &id, "旧合同");
    assert_eq!(titles(&mut fake)[0], "旧合同", "a tile can be renamed too");
    fake.rename(&page(), LIST, &id, "合同");
    let saved = fake.stop();
    let mut again = world.fake().state(saved).start();
    again.show(&page());
    assert_eq!(titles(&mut again), ["合同", "b.txt"]);
    assert_eq!(world.fs.file("C:/a.txt").unwrap(), b"12345", "the file keeps its name");
}

#[test]
fn a_missing_file_goes_by_itself_or_is_greyed_and_cleared_with_one_click() {
    let world = World::with(&["C:/a.txt", "C:/b.txt"]);
    let mut fake = world.fake().setting("removeMissing", false).start();
    drop_in(&mut fake, &["C:/a.txt", "C:/b.txt"]);
    let empty = World::with(&["C:/b.txt"]);
    let saved = fake.stop();
    let mut fake = empty.fake().setting("removeMissing", false).state(saved.clone()).start();
    fake.show(&page());
    let row = row_of(&mut fake, "a.txt");
    assert_eq!((row.title[0].tone, row.files.len()), (Tone::Dim, 0));
    assert!(fake.row_texts(&page(), LIST, 0, 2).contains(&"已失效".to_owned()));
    fake.click(&page(), "清掉 1 个已失效的");
    assert_eq!(titles(&mut fake), ["b.txt"]);
    let mut fake = empty.fake().state(saved).start();
    fake.show(&page());
    assert_eq!(titles(&mut fake), ["b.txt"]);
}

fn answer(fake: &mut Fake<FileShelf>, state: fs::State) {
    let known = fake.calls().iter().rev().find(|call| call.service == FsV1::NAME && call.method == "stat").unwrap();
    let (id, paths) = (known.id, serde_json::from_value::<Stat>(known.body.clone()).unwrap().paths.len());
    let status = Status { state, kind: Some(Kind::File), link: false, size: 9, modified_ms: None, others_can_write: None, remote: false, real: None };
    fake.reply(id, &vec![status; paths]);
}

#[test]
fn a_disk_that_does_not_answer_keeps_its_files_and_says_so() {
    let world = World::default();
    let mut fake = world.without_fs().start();
    fake.show(&page());
    drop_in(&mut fake, &["//nas/share/a.png"]);
    answer(&mut fake, fs::State::Unreachable);
    assert!(fake.row_texts(&page(), LIST, 0, 1).contains(&"连不上".to_owned()));
    assert!(row_of(&mut fake, "a.png").files.is_empty());
    answer(&mut fake, fs::State::Present);
    assert_eq!(row_of(&mut fake, "a.png").files, ["//nas/share/a.png"]);
    assert!(world.image.thumbnails().is_empty(), "nothing is read from a share");
}

#[test]
fn a_picture_on_a_mounted_share_gets_no_small_picture() {
    let world = World::with(&["/Volumes/photos/far.png", "/Users/me/near.png"]);
    world.fs.on_network("/Volumes/photos");
    let mut fake = world.fake().start();
    fake.show(&page());
    drop_in(&mut fake, &["/Volumes/photos/far.png", "/Users/me/near.png"]);
    assert_eq!(row_of(&mut fake, "far.png").files, ["/Volumes/photos/far.png"]);
    assert_eq!(world.image.thumbnails().len(), 1, "only the one on this computer is read");
}

#[test]
fn nothing_is_asked_while_the_page_is_closed() {
    let world = World::default();
    let mut fake = world.without_fs().state(json!({ "shelf": { "items": [{ "id": "f1", "path": "C:/a.txt" }] } })).start();
    fake.pass(DAY);
    let stats = |fake: &Fake<FileShelf>| fake.calls().iter().filter(|call| call.method == "stat").count();
    assert_eq!(stats(&fake), 0);
    fake.show(&page());
    assert_eq!(stats(&fake), 1);
    fake.hide(&page());
    fake.show(&page());
    assert_eq!(stats(&fake), 1, "one look at a time");
}

#[test]
fn removing_can_be_undone_and_the_files_stay() {
    let world = World::with(&["C:/a.txt", "C:/b.txt", "C:/c.txt"]);
    let mut fake = world.holding(&["C:/a.txt", "C:/b.txt", "C:/c.txt"]);
    choose(&mut fake, &["c.txt", "a.txt"], "拿掉（不删文件）");
    assert_eq!(titles(&mut fake), ["b.txt"]);
    fake.undo(&page(), "removed-1");
    assert_eq!(titles(&mut fake), ["c.txt", "b.txt", "a.txt"]);
    fake.click(&page(), "清空");
    assert_eq!(titles(&mut fake).len(), 3, "it asks first");
    fake.click(&page(), "确认清空（不删文件）");
    assert!(titles(&mut fake).is_empty());
    fake.expire(&page(), "removed-2");
    assert!(fake.toast(&page(), "removed-2").is_none());
    assert!(world.fs.file("C:/a.txt").is_some() && world.fs.trashed().is_empty());
}

#[test]
fn files_dragged_out_leave_the_list_but_pinned_ones_stay() {
    let world = World::with(&["C:/a.txt", "C:/b.txt", "C:/c.txt"]);
    let mut fake = world.holding(&["C:/a.txt", "C:/b.txt", "C:/c.txt"]);
    choose(&mut fake, &["b.txt"], "置顶");
    let ids: Vec<String> = ["a.txt", "b.txt"].iter().map(|name| id_of(&fake, name)).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    fake.drag_out(&page(), LIST, &ids);
    assert_eq!(titles(&mut fake), ["b.txt", "c.txt"]);
    assert!(world.fs.file("C:/a.txt").is_some());
    fake.undo(&page(), "removed-1");
    fake.change_settings(BTreeMap::from([("removeAfterDragOut".into(), json!(false))]));
    fake.drag_out(&page(), LIST, &ids);
    assert_eq!(titles(&mut fake).len(), 3);
}

#[test]
fn copying_takes_what_is_there_and_the_path_is_written_the_windows_way() {
    let world = World::with(&["C:/d/a.txt", "C:/d/b.txt"]);
    let mut fake = world.holding(&["C:/d/a.txt", "C:/d/b.txt"]);
    choose(&mut fake, &["b.txt", "a.txt"], "复制文件");
    assert_eq!(world.clipboard.content().files, ["C:/d/b.txt", "C:/d/a.txt"]);
    says(&mut fake, "已复制");
    choose(&mut fake, &["a.txt"], "复制路径");
    assert_eq!(world.clipboard.content().text, Some(Data::Inline("C:\\d\\a.txt".to_owned())));
}

#[test]
fn opening_goes_to_the_system_and_the_folder_opens_even_when_the_file_is_gone() {
    let world = World::with(&["C:/d/a.txt"]);
    let mut fake = world.pinned(&["C:/d/a.txt", "C:/d/gone.txt"]);
    choose(&mut fake, &["a.txt"], "打开");
    choose(&mut fake, &["gone.txt"], "打开所在文件夹");
    assert_eq!(world.shell.opened(), ["C:/d/a.txt", "C:/d"]);
    assert!(world.shell.revealed().is_empty());
}

#[test]
fn the_files_that_are_still_there_are_picked_in_their_folder() {
    let world = World::with(&["C:/d/a.txt", "C:/e/b.txt"]);
    let mut fake = world.pinned(&["C:/d/a.txt", "C:/e/b.txt", "C:/d/gone.txt"]);
    choose(&mut fake, &["a.txt", "b.txt", "gone.txt"], "打开所在文件夹");
    assert_eq!(world.shell.revealed(), [["C:/d/a.txt", "C:/e/b.txt"]]);
    assert!(world.shell.opened().is_empty());
}

#[test]
fn at_most_ten_folders_are_opened_at_once() {
    let files: Vec<String> = (0..12).map(|at| format!("C:/{at}/{at}.txt")).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let world = World::with(&files);
    let mut fake = world.pinned(&files);
    let names: Vec<String> = (0..12).map(|at| format!("{at}.txt")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    choose(&mut fake, &names, "打开所在文件夹");
    assert_eq!(world.shell.revealed()[0].len(), 10);
}

#[test]
fn a_picture_is_converted_next_to_itself_under_a_free_name() {
    let world = World::with(&["C:/d/a.png", "C:/d/a.jpg"]);
    let mut fake = world.holding(&["C:/d/a.png"]);
    let id = id_of(&fake, "a.png");
    world.fs.put(&format!("data/test-plugin/work/{id}.jpg"), "made");
    choose(&mut fake, &["a.png"], "转成 JPG");
    let run = world.image.runs().remove(0);
    assert_eq!((run.format, run.quality), (Some(Format::Jpeg), Some(85)));
    assert_eq!(run.output, Output::File(format!("work/{id}.jpg")));
    assert_eq!(world.fs.file("C:/d/a.jpg").unwrap(), b"12345", "nothing of the user is replaced");
    assert_eq!(world.fs.file("C:/d/a (1).jpg").unwrap(), b"made");
    assert_eq!(titles(&mut fake), ["a (1).jpg", "a.png"]);
}

#[test]
fn a_picture_that_fails_leaves_nothing_behind() {
    let world = World::with(&["C:/d/a.png"]);
    let mut fake = world.holding(&["C:/d/a.png"]);
    choose(&mut fake, &["a.png"], "转成 WebP");
    says(&mut fake, "已被移走或删除");
    assert_eq!(titles(&mut fake), ["a.png"]);
}

#[test]
fn packing_writes_beside_the_first_file_and_names_what_was_left_out() {
    let world = World::with(&["C:/d/a.txt", "C:/e/b.txt", "C:/e/archive.zip", "C:/e/archive (1).zip"]);
    let mut fake = world.holding(&["C:/d/a.txt", "C:/e/b.txt"]);
    world.archive.leave_out(&["one", "two", "three", "four"]);
    choose(&mut fake, &["b.txt", "a.txt"], "打包成 ZIP");
    let asked = world.archive.asked().remove(0);
    assert_eq!((asked.paths, asked.to.as_str()), (vec!["C:/e/b.txt".to_owned(), "C:/d/a.txt".to_owned()], "C:/e/archive (2).zip"));
    says(&mut fake, "没处理成：one、two、three 等 4 个");
    choose(&mut fake, &["a.txt"], "打包成 ZIP");
    assert_eq!(world.archive.asked()[1].to, "C:/d/a.zip");
}

#[test]
fn packing_too_much_says_the_limits() {
    let world = World::with(&["C:/d/a.txt"]);
    let mut fake = world.holding(&["C:/d/a.txt"]);
    world.archive.fail(Failure::new(Failure::BAD_PARAMS, "more than 2000 files"));
    choose(&mut fake, &["a.txt"], "打包成 ZIP");
    says(&mut fake, "2000 个文件");
}

#[test]
fn a_running_job_can_be_stopped() {
    let world = World::default();
    let mut fake = world.without_fs().start();
    fake.show(&page());
    drop_in(&mut fake, &["C:/a.txt"]);
    answer(&mut fake, fs::State::Present);
    choose(&mut fake, &["a.txt"], "打包成 ZIP");
    says(&mut fake, "正在处理");
    fake.click(&page(), "停下");
    says(&mut fake, "已停下");
    assert!(world.archive.asked().is_empty());
}

#[test]
fn pictures_get_a_small_picture_of_their_own_that_leaves_with_them() {
    let world = World::with(&["C:/a.png", "C:/b.txt", "//nas/c.png", "data/test-plugin/thumbs/f99.png"]);
    let mut fake = world.holding(&["C:/a.png", "C:/b.txt", "//nas/c.png"]);
    assert!(world.fs.file("data/test-plugin/thumbs/f99.png").is_none(), "one without an entry is swept");
    let id = id_of(&fake, "a.png");
    let asked = world.image.thumbnails();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].output, Output::File(format!("thumbs/{id}.png")));
    let Some(Node::Image(small)) = row_of(&mut fake, "a.png").lead.map(|node| *node) else { panic!("no picture") };
    assert_eq!(small.asset, format!("data:thumbs/{id}.png"));
    assert!(matches!(row_of(&mut fake, "b.txt").lead.map(|node| *node), Some(Node::Icon(_))));
    let own = format!("data/test-plugin/thumbs/{id}.png");
    world.fs.put(&own, "small");
    choose(&mut fake, &["a.png"], "拿掉（不删文件）");
    assert!(world.fs.file(&own).is_some(), "it may still come back");
    fake.expire(&page(), "removed-1");
    assert!(world.fs.file(&own).is_none());
    assert!(world.fs.file("C:/a.png").is_some());
}

#[test]
fn old_files_go_after_the_days_set_and_pinned_ones_stay() {
    let world = World::with(&["C:/a.txt", "C:/b.txt"]);
    let mut fake = world.fake().setting("autoCleanupDays", 1).start();
    drop_in(&mut fake, &["C:/a.txt", "C:/b.txt"]);
    choose(&mut fake, &["b.txt"], "置顶");
    assert_eq!(world.timer.set_ids(), ["clean"]);
    let saved = fake.stop();
    let mut fake = world.fake().setting("autoCleanupDays", 1).state(saved).at(START + DAY + 10).start();
    assert_eq!(titles(&mut fake), ["b.txt"]);
}

#[test]
fn the_closed_island_shows_the_count_unless_turned_off() {
    let world = World::with(&["C:/a.txt"]);
    let mut fake = world.holding(&["C:/a.txt"]);
    assert_eq!(fake.trail(COUNT).unwrap().text, "1");
    choose(&mut fake, &["a.txt"], "拿掉（不删文件）");
    assert!(fake.trail(COUNT).is_none());
    let mut fake = world.fake().setting("showCount", false).start();
    drop_in(&mut fake, &["C:/a.txt"]);
    assert!(fake.trail(COUNT).is_none());
}

#[test]
fn the_grid_shows_the_same_files_and_a_held_space_shows_more() {
    let world = World::with(&["C:/d/a.txt"]);
    let mut fake = world.holding(&["C:/d/a.txt"]);
    fake.click(&page(), "改成网格");
    assert_eq!(titles(&mut fake), ["a.txt"]);
    assert_eq!(fake.saved().unwrap()["grid"], true);
    let id = id_of(&fake, "a.txt");
    fake.peek(&page(), LIST, &id, true);
    says(&mut fake, "C:\\d\\a.txt");
    fake.peek(&page(), LIST, &id, false);
    assert!(!fake.texts(&page()).iter().any(|text| text.contains("C:\\d")));
}

fn now<T>(work: impl Future<Output = T>) -> T {
    let waker = std::task::Waker::noop();
    match std::pin::pin!(work).poll(&mut std::task::Context::from_waker(waker)) {
        std::task::Poll::Ready(done) => done,
        std::task::Poll::Pending => panic!("the fakes answer at once"),
    }
}

#[test]
fn other_plugins_can_put_files_here() {
    let world = World::with(&["C:/a.txt"]);
    let mut fake = world.fake().start();
    assert!(fake.serves().iter().any(|name| name == FileShelfV1::NAME));
    fake.send(Inbound::Call {
        id: 9_000,
        service: FileShelfV1::NAME.to_owned(),
        method: "add".to_owned(),
        body: raw(&Add { paths: vec!["C:\\a.txt".to_owned()] }).unwrap(),
        caller: vec!["@someone/else".to_owned()],
    });
    assert_eq!(titles(&mut fake), ["a.txt"]);
    assert_eq!(fake.trail(COUNT).unwrap().text, "1", "the page and the count follow");
}

#[test]
fn an_add_answers_with_ids_and_what_it_refused_and_takes_twenty_at_most() {
    let world = World::with(&["C:/a.txt", "C:/b.txt"]);
    let shelf = Shared::default();
    let paths = ["C:/a.txt", "C:/no.txt", "b", "C:/b.txt"].map(str::to_owned).to_vec();
    let (added, _) = now(serve::put(&shelf, &*world.fs, paths)).unwrap();
    assert_eq!((added.ids.len(), added.refused), (2, vec!["b".to_owned(), "C:/no.txt".to_owned()]));
    let entry = shelf.lock().find(&added.ids[0]).unwrap().entry();
    assert_eq!((entry.path.as_str(), entry.name.as_str(), entry.size, entry.state), ("C:/a.txt", "a.txt", 5, State::Present));
    let many = vec!["C:/a.txt".to_owned(); MAX_PATHS + 1];
    assert_eq!(now(serve::put(&shelf, &*world.fs, many)).unwrap_err().code, Failure::BAD_PARAMS);
}

#[test]
fn files_dropped_when_closed_or_in_grid_or_with_duplicates_land_cleanly() {
    let world = World::with(&["C:/first.txt", "C:/second.txt"]);
    let mut fake = world.fake().start();
    fake.drop_files(&page(), LIST, &["C:/first.txt"]);
    fake.show(&page());
    assert_eq!(titles(&mut fake), ["first.txt"]);
    assert_eq!(fake.trail(COUNT).unwrap().text, "1");

    fake.click(&page(), "改成网格");
    let dupes: Vec<&str> = vec!["C:/second.txt"; 210];
    drop_in(&mut fake, &dupes);
    assert_eq!(titles(&mut fake), ["second.txt", "first.txt"]);
    assert!(!fake.texts(&page()).iter().any(|t| t.contains("放满了")));
}

#[test]
fn a_five_thousand_file_drop_and_hundred_long_names_keep_within_limits() {
    let long_stem = "very_long_filename_segment_".repeat(8);
    let many_paths: Vec<String> = (0..5_000)
        .map(|at| {
            if at < 120 {
                format!("C:/deep/{long_stem}_{at:03}.txt")
            } else {
                format!("C:/bulk/item_{at:04}.txt")
            }
        })
        .collect();
    let present: Vec<&str> = many_paths[..120].iter().map(String::as_str).collect();
    let world = World::with(&present);
    let mut fake = world.fake().setting("maxItems", 100).start();
    fake.show(&page());
    let all_refs: Vec<&str> = many_paths.iter().map(String::as_str).collect();
    drop_in(&mut fake, &all_refs);
    assert_eq!(titles(&mut fake).len(), 100);
    let tree = fake.render(&page());
    assert!(serde_json::to_vec(&tree).unwrap().len() < 256 * 1024);
    assert!(serde_json::to_vec(fake.saved().unwrap()).unwrap().len() < 1024 * 1024);
}

#[test]
fn pictures_over_fifty_mb_are_refused_for_conversion_and_skipped_for_thumbnails() {
    let world = World::default();
    world.fs.put("C:/huge.png", vec![1_u8; 8]);
    let mut fake = world.without_fs().start();
    fake.show(&page());
    drop_in(&mut fake, &["C:/huge.png"]);
    let call = fake.calls().iter().rev().find(|c| c.service == FsV1::NAME && c.method == "stat").unwrap().id;
    let big_status = Status {
        state: fs::State::Present,
        kind: Some(Kind::File),
        link: false,
        size: 51 * 1024 * 1024,
        modified_ms: None,
        others_can_write: None,
        real: None,
        remote: false,
    };
    fake.reply(call, &vec![big_status.clone()]);
    let look_call = fake.calls().iter().rev().find(|c| c.service == FsV1::NAME && c.method == "stat").unwrap().id;
    fake.reply(look_call, &vec![big_status.clone()]);

    assert!(world.image.thumbnails().is_empty(), "51 MB picture does not ask for a thumbnail");
    choose(&mut fake, &["huge.png"], "转成 JPG");
    let convert_stat = fake.calls().iter().rev().find(|c| c.service == FsV1::NAME && c.method == "stat").unwrap().id;
    fake.reply(convert_stat, &vec![big_status]);
    assert!(world.image.runs().is_empty());
    says(&mut fake, "超过 50 MB");
}

#[test]
fn programs_are_refused_on_open_and_at_most_ten_files_open_at_once() {
    let mut files: Vec<String> = (0..12).map(|at| format!("C:/docs/{at}.txt")).collect();
    files.push("C:/bin/tool.exe".to_owned());
    let refs: Vec<&str> = files.iter().map(String::as_str).collect();
    let world = World::with(&refs);
    world.shell.refuse(&[".exe"]);
    let mut fake = world.holding(&refs);

    choose(&mut fake, &["tool.exe"], "打开");
    says(&mut fake, "程序不能从这里打开");

    let doc_names: Vec<String> = (0..12).map(|at| format!("{at}.txt")).collect();
    let doc_refs: Vec<&str> = doc_names.iter().map(String::as_str).collect();
    choose(&mut fake, &doc_refs, "打开");
    assert_eq!(world.shell.opened().len(), 10);
}

#[test]
fn service_list_and_clean_timer_and_filter_tabs_and_peek_thumbnail_work() {
    let world = World::with(&["C:/pic.png", "C:/doc.pdf", "C:/folder/sub.txt"]);
    world.image.set_info(Info { width: 200, height: 150, format: Format::Png, size: 1024 });
    let mut fake = world.fake().setting("autoCleanupDays", 1).start();
    fake.show(&page());
    drop_in(&mut fake, &["C:/pic.png", "C:/doc.pdf", "C:/folder"]);

    assert!(matches!(
        row_of(&mut fake, "doc.pdf").lead.map(|n| *n),
        Some(Node::Icon(ref icon)) if icon.source == IconSource::FileType("pdf".to_owned())
    ));
    assert!(matches!(
        row_of(&mut fake, "folder").lead.map(|n| *n),
        Some(Node::Icon(ref icon)) if icon.source == IconSource::Name("folder".to_owned())
    ));

    let pic_id = id_of(&fake, "pic.png");
    fake.peek(&page(), LIST, &pic_id, true);
    let tree_json = serde_json::to_string(&fake.render(&page())).unwrap();
    assert!(tree_json.contains(&format!("data:thumbs/{pic_id}.png")));
    fake.peek(&page(), LIST, &pic_id, false);

    fake.act(&page(), UserAct { action: Action::of(&Act::Filter), value: Some(json!("pinned")), ..UserAct::default() });
    says(&mut fake, "还没有置顶的文件");

    fake.act(&page(), UserAct { action: Action::of(&Act::Filter), value: Some(json!("all")), ..UserAct::default() });
    let doc_id = id_of(&fake, "doc.pdf");
    fake.act(&page(), UserAct { action: Action::of(&Act::Picked), value: Some(json!([pic_id.clone(), doc_id.clone()])), ..UserAct::default() });
    choose(&mut fake, &["pic.png"], "置顶");
    fake.act(&page(), UserAct { action: Action::of(&Act::Filter), value: Some(json!("pinned")), ..UserAct::default() });
    assert_eq!(titles(&mut fake), ["pic.png"]);
    assert_eq!(fake.plugin().screen.picked, [pic_id]);

    fake.type_into(&page(), SEARCH, "no-such-file");
    says(&mut fake, "没有匹配的文件");
    fake.type_into(&page(), SEARCH, "");
    fake.act(&page(), UserAct { action: Action::of(&Act::Filter), value: Some(json!("all")), ..UserAct::default() });

    fake.send(Inbound::Call {
        id: 9_100,
        service: FileShelfV1::NAME.to_owned(),
        method: "list".to_owned(),
        body: raw(&()).unwrap(),
        caller: vec!["@someone/else".to_owned()],
    });
    let listed: Vec<Entry> = fake.plugin().shelf.lock().items.iter().map(|i| i.entry()).collect();
    assert_eq!(listed.len(), 3);

    fake.pass(DAY + 10);
    fake.emit(TimerV1::due(), &Due { id: "clean".to_owned(), seq: 1, due_ms: 0, fired_ms: 0, missed: false });
    assert_eq!(titles(&mut fake), ["pic.png"]);
}

#[test]
fn unreachable_disk_during_pack_says_unreachable_and_pinned_missing_stays_greyed() {
    let world = World::default();
    let mut fake = world.without_fs().start();
    fake.show(&page());
    drop_in(&mut fake, &["//nas/share/doc.txt"]);
    answer(&mut fake, fs::State::Present);
    answer(&mut fake, fs::State::Present);

    choose(&mut fake, &["doc.txt"], "打包成 ZIP");
    let present_stat = fake.calls().iter().rev().find(|c| c.service == FsV1::NAME && c.method == "stat").unwrap().id;
    let ok = Status { state: fs::State::Present, kind: Some(Kind::File), link: false, size: 9, modified_ms: None, others_can_write: None, real: None, remote: false };
    fake.reply(present_stat, &vec![ok]);
    answer(&mut fake, fs::State::Unreachable);
    says(&mut fake, "暂时连不上");

    let world2 = World::with(&["C:/stay.txt"]);
    let mut fake2 = world2
        .fake()
        .state(json!({
            "imported": true,
            "shelf": {
                "items": [
                    {"id": "f0", "path": "C:/stay.txt", "pinned": true},
                    {"id": "f1", "path": "C:/gone-pin.txt", "pinned": true},
                    {"id": "f2", "path": "C:/gone-plain.txt", "pinned": false}
                ]
            }
        }))
        .start();
    fake2.show(&page());
    assert_eq!(titles(&mut fake2), ["stay.txt", "gone-pin.txt"]);
    assert_eq!(row_of(&mut fake2, "gone-pin.txt").title[0].tone, Tone::Dim);
}

#[test]
fn page_and_collapsed_bar_pass_shared_surface_audit_in_both_languages() {
    let bar = Surface::new(Point::Collapsed, COUNT);
    for locale in LOCALES {
        let empty_world = World::default();
        let mut empty_fake = empty_world.fake().locale(locale).start();
        empty_fake.show(&page());
        empty_fake.audit(&page());

        let world = World::with(&["C:/docs/report.pdf", "C:/docs/photo.png", "C:/docs/archive.zip"]);
        world.archive.leave_out(&["alpha.txt", "beta.txt", "gamma.txt", "delta.txt"]);
        let mut fake = world
            .fake()
            .locale(locale)
            .setting("removeMissing", false)
            .state(json!({
                "imported": true,
                "shelf": {
                    "items": [
                        {"id": "f0", "path": "C:/docs/report.pdf", "label": "Contract", "addedMs": 30, "pinned": true},
                        {"id": "f1", "path": "C:/docs/photo.png", "addedMs": 20, "pinned": false},
                        {"id": "f2", "path": "C:/docs/vanished.txt", "addedMs": 10, "pinned": false}
                    ],
                    "next": 3
                }
            }))
            .start();
        fake.show(&page());
        fake.audit(&page());
        fake.audit(&bar);

        fake.act(&page(), UserAct { action: Action::of(&Act::Picked), value: Some(json!(["f0", "f1"])), ..UserAct::default() });
        fake.audit(&page());

        fake.peek(&page(), LIST, "f1", true);
        fake.audit(&page());
        fake.peek(&page(), LIST, "f1", false);

        let clear_missing = if locale == "en" { "Clear 1 missing" } else { "清掉 1 个已失效的" };
        fake.click(&page(), clear_missing);
        fake.audit(&page());
        fake.undo(&page(), "removed-1");

        let pack_label = if locale == "en" { "Pack as ZIP" } else { "打包成 ZIP" };
        fake.click(&page(), pack_label);
        fake.audit(&page());

        fake.act(&page(), UserAct { action: Action::of(&Act::Filter), value: Some(json!("pinned")), ..UserAct::default() });
        fake.type_into(&page(), SEARCH, "zz-no-match");
        fake.audit(&page());

        let grid_label = if locale == "en" { "Show as grid" } else { "改成网格" };
        fake.type_into(&page(), SEARCH, "");
        fake.act(&page(), UserAct { action: Action::of(&Act::Filter), value: Some(json!("all")), ..UserAct::default() });
        fake.click(&page(), grid_label);
        fake.audit(&page());
    }
}
