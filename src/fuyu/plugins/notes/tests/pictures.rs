use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_contracts_search::source::{FakeSources, SearchSourceV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::blob::{Blob, BlobV1, FakeBlob, Id};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, Format, ImageV1, Output};
use fuyu_system_image::{Error, Source};
use notes::Notes;
use notes::book::{MAX_CHARS, lock};

const OWN: &str = "test-plugin";

#[derive(Default)]
struct World {
    fs: Arc<FakeFs>,
    image: Arc<FakeImage>,
    blob: Arc<FakeBlob>,
}

impl World {
    fn start(&self) -> Fake<Notes> {
        Fake::new()
            .manifest(include_str!("../Cargo.toml"))
            .serve::<DbV1>(Arc::new(FakeDb::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<SearchSourceV1>(Arc::new(FakeSources::default()))
            .serve::<FsV1>(self.fs.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<BlobV1>(self.blob.clone())
            .start()
    }

    fn copied(&self) -> u64 {
        self.blob.put(OWN, b"picture".to_vec())
    }

    fn held(&self, id: u64) -> bool {
        let caller = Caller::of(&Arc::from(OWN));
        let mut size = self.blob.size(caller, Id::new(id));
        matches!(size.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(_)))
    }

    fn files(&self) -> Vec<String> {
        let runs = self.image.runs().into_iter();
        runs.filter_map(|run| if let Output::File(path) = run.output { Some(path) } else { None }).collect()
    }
}

fn page() -> Surface {
    Surface::page("main")
}

fn key(fake: &Fake<Notes>) -> String {
    let id = &fake.plugin().open.as_ref().expect("an editor is open").id;
    format!("body-{id}-{}", lock(&fake.plugin().book).revision(id))
}

fn paste(fake: &mut Fake<Notes>, blobs: &[u64]) {
    let key = key(fake);
    fake.paste_pictures(&page(), &key, blobs);
}

fn write(fake: &mut Fake<Notes>, words: &str) {
    let key = key(fake);
    fake.type_into(&page(), &key, words);
}

fn content(fake: &Fake<Notes>) -> String {
    let book = lock(&fake.plugin().book);
    assert_eq!(book.notes.len(), 1);
    book.notes[0].content.clone()
}

fn tag(path: &str) -> String {
    format!("![图片](<{path}>)")
}

#[test]
fn a_pasted_picture_is_stored_and_put_where_the_cursor_is() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    write(&mut fake, "茶");
    let (shown, blob) = (key(&fake), world.copied());
    paste(&mut fake, &[blob]);
    let run = world.image.runs().remove(0);
    assert_eq!((run.source, run.format), (Source::Blob(blob), Some(Format::Png)));
    let line = tag(&world.files()[0]);
    assert_eq!(content(&fake), format!("茶\n{line}"));
    assert_eq!(fake.take_edits(), [(page(), shown.clone(), Edit::Insert(format!("\n{line}\n")))]);
    assert_eq!(key(&fake), shown, "the box stays, with the cursor and what was typed meanwhile");
    assert!(!world.held(blob));
    let tree = serde_json::to_string(&fake.render(&page())).unwrap();
    assert_eq!(tree.matches(&format!("data:{}", world.files()[0])).count(), 2, "a small one and a large one: {tree}");
}

#[test]
fn words_that_were_on_their_way_do_not_push_the_picture_out() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    write(&mut fake, "茶");
    paste(&mut fake, &[world.copied()]);
    let line = tag(&world.files()[0]);
    write(&mut fake, "茶和水");
    assert_eq!(content(&fake), format!("茶和水\n{line}"));
    write(&mut fake, &format!("茶\n{line}\n和水"));
    assert_eq!(content(&fake), format!("茶\n{line}\n和水"));
    write(&mut fake, "茶和水");
    assert_eq!(content(&fake), "茶和水", "the user took it out");
}

#[test]
fn several_pictures_keep_their_order_and_a_blank_note_with_one_is_kept() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    let blobs = [world.copied(), world.copied()];
    paste(&mut fake, &blobs);
    let last = world.copied();
    paste(&mut fake, &[last]);
    let runs = world.image.runs();
    assert_eq!(runs.iter().map(|run| run.source.clone()).collect::<Vec<_>>(), [blobs[0], blobs[1], last].map(Source::Blob));
    let lines: Vec<String> = world.files().iter().map(|path| tag(path)).collect();
    assert_eq!(content(&fake), lines.join("\n"));
    let edits: Vec<Edit> = fake.take_edits().into_iter().map(|(_, _, edit)| edit).collect();
    assert_eq!(edits[0], Edit::Insert(format!("{}\n{}\n", lines[0], lines[1])));
    fake.click(&page(), "返回笔记列表");
    assert_eq!(content(&fake), lines.join("\n"));
}

#[test]
fn a_picture_that_cannot_be_stored_says_so_and_changes_nothing() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    write(&mut fake, "茶");
    world.image.set_failure(Some(Error::invalid("not a picture")));
    let blob = world.copied();
    paste(&mut fake, &[blob]);
    let says = |fake: &mut Fake<Notes>| fake.texts(&page()).iter().any(|text| text == "有图片没存上，可以再贴一次");
    assert!(says(&mut fake) && !world.held(blob));
    assert_eq!(content(&fake), "茶");
    assert!(fake.take_edits().is_empty());
    world.image.set_failure(None);
    paste(&mut fake, &[world.copied()]);
    assert!(!says(&mut fake) && content(&fake).contains("![图片]"));
}

#[test]
fn a_full_note_takes_no_picture_and_leaves_no_file() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    let words = "字".repeat(MAX_CHARS - 5);
    write(&mut fake, &words);
    let made = format!("data/{OWN}/images/note-{}-2.png", fake.now());
    world.fs.put(&made, b"picture".to_vec());
    paste(&mut fake, &[world.copied()]);
    assert_eq!(content(&fake), words);
    assert!(fake.texts(&page()).iter().any(|text| text == "笔记写满了，图片没有放进来"));
    assert_eq!(world.fs.trashed(), [made]);
}

#[test]
fn a_note_too_long_to_edit_still_shows_its_pictures() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    write(&mut fake, "茶");
    lock(&fake.plugin().book).notes[0].content = format!("{}\n{}", "字".repeat(MAX_CHARS), tag("images/a.png"));
    let tree = serde_json::to_string(&fake.render(&page())).unwrap();
    assert!(tree.contains("data:images/a.png") && !tree.contains("移除这张图片"));
}

#[test]
fn a_row_without_a_title_says_what_is_in_the_note() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    let blobs = [world.copied(), world.copied()];
    paste(&mut fake, &blobs);
    fake.click(&page(), "返回笔记列表");
    let title = |fake: &mut Fake<Notes>| fake.rows(&page(), "notes", 0, 1)[0].title[0].text.clone();
    assert_eq!(title(&mut fake), "2 张图片");
    let id = lock(&fake.plugin().book).notes[0].id.clone();
    let line = lock(&fake.plugin().book).notes[0].content.clone();
    lock(&fake.plugin().book).notes[0].content = format!("# 茶\n{line}");
    assert_eq!((title(&mut fake), lock(&fake.plugin().book).notes[0].id.clone()), ("茶".to_owned(), id));
}
