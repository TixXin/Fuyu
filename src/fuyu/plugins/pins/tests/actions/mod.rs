use crate::desk::Desk;
use fuyu_system_data::fs::KnownDirs;
use fuyu_system_image::image::{Format, Output};
use fuyu_system_image::ocr::Recognized;
use fuyu_system_image::{Error, Source};
use fuyu_system_input::clipboard::Data;
use pins::save::stem;

fn said(desk: &Desk) -> Vec<String> {
    desk.windows.said().into_iter().map(|say| say.text).collect()
}

#[test]
fn copy_puts_the_file_on_the_clipboard() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    desk.choose(&mut fake, "pin-1", "copy");
    assert_eq!(desk.clipboard.content().image, Some(Data::Path("pins/pin-1-0.png".to_owned())));
    assert_eq!(said(&desk), ["已复制"]);
}

#[test]
fn save_writes_where_the_settings_say() {
    let desk = Desk::new();
    desk.fs.set_known(KnownDirs { pictures: Some("C:/Users/me/Pictures".to_owned()), ..KnownDirs::default() });
    let mut fake = desk.fake().setting("saveFormat", "jpeg").start();
    desk.pin(&mut fake, "C:/a.png", None);
    desk.choose(&mut fake, "pin-1", "save");

    let run = desk.image.runs().pop().expect("run");
    assert_eq!(run.source, Source::Path("pins/pin-1-0.png".to_owned()));
    assert_eq!((run.format, run.quality), (Some(Format::Jpeg), Some(90)));
    let Output::File(path) = run.output else { panic!("a file") };
    assert_eq!(path, "C:/Users/me/Pictures/浮屿截图/Fuyu_2027-01-15_16-00-00.jpg");
    assert_eq!(said(&desk), [format!("已保存到 {path}")]);

    desk.fs.put(&path, "taken");
    desk.choose(&mut fake, "pin-1", "save");
    let Output::File(second) = desk.image.runs().pop().expect("run").output else { panic!("a file") };
    assert_eq!(second, "C:/Users/me/Pictures/浮屿截图/Fuyu_2027-01-15_16-00-00_2.jpg");
}

#[test]
fn save_refuses_a_folder_that_is_not_a_full_path() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("saveFolder", "shots").start();
    desk.pin(&mut fake, "C:/a.png", None);
    let runs = desk.image.runs().len();
    desk.choose(&mut fake, "pin-1", "save");
    assert_eq!(desk.image.runs().len(), runs);
    assert_eq!(said(&desk), ["保存位置要写完整路径"]);
}

#[test]
fn file_names_are_cleaned() {
    let at = 1_800_000_000_000;
    assert_eq!(stem("", at), "Fuyu_2027-01-15_08-00-00");
    assert_eq!(stem("  a/b:c*? {app} __ {title} ", at), "abc");
    assert_eq!(stem("...", at), "Fuyu_2027-01-15_08-00-00");
    assert_eq!(stem("CON", at), "CON_");
    assert_eq!(stem("com1.final", at), "com1.final_");
    assert_eq!(stem(&"x".repeat(300), at).len(), 120);
}

#[test]
fn reading_text_says_what_happened() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);

    desk.choose(&mut fake, "pin-1", "text");
    assert_eq!(said(&desk), ["正在识别文字…", "没有识别到文字"]);
    assert_eq!(desk.clipboard.content().text, None);

    desk.ocr.set_text(Recognized { text: "hello".to_owned(), ..Recognized::default() });
    desk.choose(&mut fake, "pin-1", "text");
    assert_eq!(said(&desk).last().map(String::as_str), Some("已复制识别出的文字"));
    assert_eq!(desk.clipboard.content().text, Some(Data::Inline("hello".to_owned())));
    assert_eq!(desk.ocr.asked()[0].source, Source::Path("pins/pin-1-0.png".to_owned()));

    desk.ocr.set_failure(Some(Error::unsupported("no language")));
    desk.choose(&mut fake, "pin-1", "text");
    assert_eq!(said(&desk).last().map(String::as_str), Some("系统没装识别文字用的语言"));
}

#[test]
fn a_change_that_fails_keeps_the_picture() {
    let desk = Desk::new();
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    desk.image.set_failure(Some(Error::unsupported("broken")));
    desk.choose(&mut fake, "pin-1", "left");
    assert_eq!(desk.windows.pin("pin-1").expect("window").path, "pins/pin-1-0.png");
    assert_eq!(said(&desk), ["这张图改不了"]);
}

#[test]
fn a_picture_that_cannot_be_read_is_not_pinned() {
    let desk = Desk::new();
    desk.image.set_failure(Some(Error::not_found("gone")));
    let mut fake = desk.start();
    desk.pin(&mut fake, "C:/a.png", None);
    assert!(desk.windows.pins().is_empty());
    assert!(fake.saved().is_none_or(|state| state["pins"].as_array().is_none_or(Vec::is_empty)));
}
