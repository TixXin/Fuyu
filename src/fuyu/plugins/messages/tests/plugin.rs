use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
use messages::MessagesPlugin;

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn an_empty_page_says_so() {
    assert_texts(MessagesPlugin::TEXT);
    let mut fake = Fake::<MessagesPlugin>::new().manifest(CARGO).start();
    assert!(fake.texts(&Surface::page("main")).contains(&"没有新消息".to_owned()));
}
