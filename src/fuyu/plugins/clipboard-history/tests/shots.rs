use clipboard_history::{Act, History, LIST};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{IconSource, Node};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, Info, Output};
use fuyu_system_input::clipboard::{Change, Content, Data, Kind};

#[allow(dead_code)]
mod support;
use support::*;

const SHOT: &str = "C:/shots/one.PNG";

fn files(paths: &[&str]) -> Change {
    let files = paths.iter().map(|path| (*path).to_owned()).collect();
    Change { kinds: vec![Kind::Files], content: Content { files, ..Content::default() }, ..Change::default() }
}

fn screenshot(world: &World, paths: &[&str], by: &str) -> Change {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 2, 0, 0, 0, 3, 8, 6, 0, 0, 0]);
    let mut change = files(paths);
    change.content.image = Some(Data::Blob(world.blob.put(OWN, png)));
    change.kinds.push(Kind::Image);
    change.written_by = Some(by.to_owned());
    change
}

fn shown(fake: &mut Fake<History>, at: u32) -> Option<String> {
    let lead = fake.rows(&page(), LIST, at, at + 1).remove(0).lead.expect("something in front");
    match *lead {
        Node::Image(image) => Some(image.asset),
        Node::Icon(icon) => {
            assert!(matches!(icon.source, IconSource::FileType(_)), "{icon:?}");
            None
        }
        other => panic!("{other:?}"),
    }
}

fn data(path: &str) -> String {
    format!("data/{OWN}/{path}")
}

#[test]
fn a_screenshot_that_also_names_its_file_is_recorded_as_a_picture() {
    let kinds = |by: &str, paths: &[&str], images: bool, keep: bool| {
        let mut world = World::new();
        let mut fake = world.fake().setting("captureImages", images).setting("captureFiles", keep).start();
        let change = screenshot(&world, paths, by);
        world.copy(&mut fake, change);
        titles(&mut fake)
    };
    let ours = "@fuyu/screenshot";
    assert_eq!(kinds(ours, &[SHOT], true, true), ["图片 2×3"]);
    assert_eq!(kinds(ours, &[SHOT], true, false), ["图片 2×3"]);
    assert_eq!(kinds(ours, &[SHOT], false, true), ["one.PNG"], "pictures are not recorded");
    assert_eq!(kinds(ours, &[SHOT, "C:/shots/two.png"], true, true), ["one.PNG +1"]);
    assert_eq!(kinds("@someone/else", &[SHOT], true, true), ["one.PNG"]);
    assert!(kinds(ours, &[SHOT], false, false).is_empty());
}

#[test]
fn a_copied_picture_file_shows_a_small_picture_of_its_own() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.copy(&mut fake, files(&[SHOT]));
    let asked = world.image.thumbnails();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].source, Source::Path(SHOT.to_owned()));
    let Output::File(made) = &asked[0].output else { panic!("a file of its own") };
    assert!(made.starts_with("images/"), "{made}");
    assert_eq!(shown(&mut fake, 0), Some(format!("data:{made}")));
    assert_eq!(titles(&mut fake), ["one.PNG"]);
    assert!(world.stored().contains(made), "it is still there after a restart");

    let id = ids(&mut fake).remove(0);
    act(&mut fake, &Act::Show(id), None);
    assert!(serde_json::to_string(&fake.render(&page())).unwrap().contains(made.as_str()));
    act(&mut fake, &Act::Back, None);
    fake.show(&page());
    assert_eq!(world.image.thumbnails().len(), 1, "made once");
}

#[test]
fn only_a_single_picture_on_this_computer_is_read_and_a_broken_one_once() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    for paths in [&["C:/a.txt"][..], &["C:/a.png", "C:/b.png"], &["//server/share/a.png"], &["C:/folder"]] {
        world.copy(&mut fake, files(paths));
    }
    assert!(world.image.thumbnails().is_empty());

    world.image.set_info(Info { width: 9, height: 9, format: Format::Png, size: 41 * 1024 * 1024 });
    world.copy(&mut fake, files(&["C:/huge.png"]));
    fake.show(&page());
    assert!(world.image.thumbnails().is_empty(), "too large to read");
    assert_eq!(shown(&mut fake, 0), None);
}

#[test]
fn the_small_picture_goes_with_its_entry_and_is_made_anew_when_copied_again() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.copy(&mut fake, files(&[SHOT]));
    let first = shown(&mut fake, 0).unwrap().replace("data:", "");
    world.fs.put(&data(&first), b"small".to_vec());
    world.text(&mut fake, "words");
    world.copy(&mut fake, files(&[SHOT]));
    let second = shown(&mut fake, 0).unwrap().replace("data:", "");
    assert_ne!(first, second, "the file may have changed since");
    assert!(world.fs.file(&data(&first)).is_none());

    world.fs.put(&data(&second), b"small".to_vec());
    let id = ids(&mut fake).remove(0);
    act(&mut fake, &Act::Remove(id), None);
    assert!(world.fs.file(&data(&second)).is_some(), "it can still be undone");
    fake.pass(10_001);
    ring(&mut fake, "undo");
    assert!(world.fs.file(&data(&second)).is_none());
}
