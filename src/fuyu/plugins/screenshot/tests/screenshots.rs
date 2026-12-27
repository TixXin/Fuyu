mod desk;

use desk::world::Builder;
use fuyu_contracts_capture::screenshots::{BAD_FOLDER, SERVICE, Take, Taken, Then};
use fuyu_plugin::Failure;
use fuyu_system_image::image::{Format, Info, Output};
use fuyu_system_image::ocr::Recognized;
use fuyu_system_image::{Error as ImageError, Source};
use fuyu_system_input::clipboard::Data;

const CALLER: &str = "@fuyu/pins";

#[test]
fn take_copies_into_history_writes_clipboard_and_shows_card() {
    let mut world = Builder::new().data_dir("C:/Users/me/fuyu-data").start();
    assert!(world.serves.iter().any(|name| name == SERVICE));
    assert_eq!(screenshot::save::BAD_FOLDER, BAD_FOLDER);

    world.desk.image.set_info(Info::new(320, 180, Format::Png, 64));
    world.desk.ocr.set_text(Recognized::new().with_text("captured words".to_owned()));

    let taken: Taken = world
        .call(CALLER, SERVICE, "take", &Take::new().with_path("C:/temp/incoming.png".to_owned()).with_then(Then::Copy))
        .expect("taken");
    assert_eq!(taken.path, None);

    let runs = world.desk.image.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].source, Source::Path("C:/temp/incoming.png".to_owned()));
    assert!(runs[0].steps.is_empty());
    assert_eq!(runs[0].format, Some(Format::Png));
    assert_eq!(runs[0].output, Output::File("history/Fuyu_2027-01-15_16-00-00.png".to_owned()));

    let expected_history = "C:/Users/me/fuyu-data/history/Fuyu_2027-01-15_16-00-00.png";
    let clip = world.desk.clipboard.content();
    assert_eq!(clip.image, Some(Data::Path(expected_history.to_owned())));
    assert_eq!(clip.files, [expected_history]);
    assert_eq!(world.banner("card").expect("card").title, "截图已复制");

    let saved = world.state.expect("state");
    assert_eq!(saved["history"][0]["width"], 320);
    assert_eq!(saved["history"][0]["height"], 180);
    assert_eq!(saved["history"][0]["text"], "captured words");
}

#[test]
fn take_saves_with_configured_folder_template_and_format_and_respects_history_and_card_settings() {
    let mut world = Builder::new()
        .setting("saveFolder", r"C:\Shots\Out")
        .setting("saveFormat", "jpeg")
        .setting("fileName", "ext_{date}")
        .setting("cardSeconds", 0)
        .start();
    let taken: Taken = world
        .call(CALLER, SERVICE, "take", &Take::new().with_path("C:/temp/one.png".to_owned()).with_then(Then::Save))
        .expect("saved");
    assert_eq!(taken.path.as_deref(), Some("C:/Shots/Out/ext_2027-01-15.jpg"));
    assert!(world.banner("card").is_none(), "cardSeconds 0 suppresses card");
    let runs = world.desk.image.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].output, Output::File("history/ext_2027-01-15.png".to_owned()));
    assert_eq!((runs[1].format, runs[1].quality), (Some(Format::Jpeg), Some(90)));
    assert_eq!(runs[1].output, Output::File("C:/Shots/Out/ext_2027-01-15.jpg".to_owned()));

    let mut no_history = Builder::new().setting("historyDays", 0).setting("saveFormat", "webp").start();
    let saved_no_hist: Taken = no_history
        .call(CALLER, SERVICE, "take", &Take::new().with_path("C:/temp/two.png".to_owned()).with_then(Then::Save))
        .expect("saved without history");
    assert_eq!(
        saved_no_hist.path.as_deref(),
        Some("C:/Users/test/Pictures/浮屿截图/Fuyu_2027-01-15_16-00-00.webp")
    );
    assert_eq!(no_history.desk.image.runs().len(), 1);
    assert_eq!(no_history.banner("card").expect("card").title, "截图已保存");
    assert!(no_history.state.as_ref().and_then(|s| s["history"].as_array()).is_none_or(Vec::is_empty));

    let mut copy_no_hist = Builder::new().setting("historyDays", 0).start();
    let copied: Taken = copy_no_hist
        .call(CALLER, SERVICE, "take", &Take::new().with_path("C:/temp/three.png".to_owned()).with_then(Then::Copy))
        .expect("copied without history");
    assert_eq!(copied.path, None);
    assert!(matches!(copy_no_hist.desk.clipboard.content().image, Some(Data::Blob(_))));
    assert!(copy_no_hist.banner("card").is_none());
}

#[test]
fn take_rejects_empty_missing_broken_and_bad_folder_leaving_no_history_or_files() {
    let mut world = Builder::new().start();

    let empty = world.call::<Taken>(CALLER, SERVICE, "take", &Take::new().with_path("   ".to_owned()).with_then(Then::Copy)).unwrap_err();
    assert_eq!(empty.code, Failure::BAD_PARAMS);
    assert!(world.desk.image.runs().is_empty());

    world.desk.image.set_failure(Some(ImageError::not_found("missing")));
    let missing = world
        .call::<Taken>(CALLER, SERVICE, "take", &Take::new().with_path("C:/temp/gone.png".to_owned()).with_then(Then::Copy))
        .unwrap_err();
    assert_eq!(missing.code, Failure::NOT_FOUND);

    world.desk.image.set_failure(Some(ImageError::invalid("not a picture")));
    let broken = world
        .call::<Taken>(CALLER, SERVICE, "take", &Take::new().with_path("C:/temp/notes.txt".to_owned()).with_then(Then::Save))
        .unwrap_err();
    assert_eq!(broken.code, Failure::BAD_PARAMS);
    world.desk.image.set_failure(None);

    let mut bad_dir = Builder::new().setting("saveFolder", "relative/shots").start();
    let bad = bad_dir
        .call::<Taken>(CALLER, SERVICE, "take", &Take::new().with_path("C:/temp/good.png".to_owned()).with_then(Then::Save))
        .unwrap_err();
    assert_eq!(bad.code, BAD_FOLDER);
    assert!(bad_dir.desk.image.runs().is_empty(), "bad folder fails before copying into history");

    assert!(world.state.as_ref().and_then(|s| s["history"].as_array()).is_none_or(Vec::is_empty));
    assert!(bad_dir.state.as_ref().and_then(|s| s["history"].as_array()).is_none_or(Vec::is_empty));
    assert!(world.banner("card").is_none());
}

#[test]
fn concurrent_takes_never_collide_on_history_or_saved_file_names() {
    let mut world = Builder::new().start();
    let requests = [
        Take::new().with_path("C:/temp/1.png".to_owned()).with_then(Then::Save),
        Take::new().with_path("C:/temp/2.png".to_owned()).with_then(Then::Save),
        Take::new().with_path("C:/temp/3.png".to_owned()).with_then(Then::Copy),
    ];
    let answers: Vec<Result<Taken, Failure>> = world.call_many(CALLER, SERVICE, "take", &requests);
    let saved_paths: Vec<Option<String>> = answers.into_iter().map(|r| r.expect("ok").path).collect();
    assert_eq!(
        saved_paths,
        [
            Some("C:/Users/test/Pictures/浮屿截图/Fuyu_2027-01-15_16-00-00.png".to_owned()),
            Some("C:/Users/test/Pictures/浮屿截图/Fuyu_2027-01-15_16-00-00_2.png".to_owned()),
            None,
        ]
    );
    let state = world.state.expect("state");
    let mut names: Vec<&str> = state["history"]
        .as_array()
        .expect("history")
        .iter()
        .map(|item| item["name"].as_str().expect("name"))
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "Fuyu_2027-01-15_16-00-00.png",
            "Fuyu_2027-01-15_16-00-00_2.png",
            "Fuyu_2027-01-15_16-00-00_3.png",
        ]
    );
}
