use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
use file_shelf::FileShelf;

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn an_empty_page_says_so() {
    assert_texts(FileShelf::TEXT);
    let mut fake = Fake::<FileShelf>::new().manifest(CARGO).start();
    assert!(fake.texts(&Surface::page("main")).contains(&"还没有文件".to_owned()));
}
