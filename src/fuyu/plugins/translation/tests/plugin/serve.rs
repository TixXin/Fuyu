use fuyu_contracts_ai::translation::{Show, TranslationV1};
use fuyu_plugin::api::{Contract, Inbound, raw};
use fuyu_plugin::fake::Fake;
use translation::{PEEK, Translation, surface};

use crate::desk::Desk;

fn show(fake: &mut Fake<Translation>, text: &str, translated: Option<&str>) {
    let request = Show { text: text.to_owned(), translated: translated.map(str::to_owned) };
    fake.send(Inbound::Call {
        id: 9_000,
        service: TranslationV1::NAME.to_owned(),
        method: "show".to_owned(),
        body: raw(&request).expect("request"),
        caller: vec!["@fuyu/screenshot".to_owned()],
    });
}

fn shown(fake: &Fake<Translation>) -> Option<String> {
    fake.line(PEEK).map(|line| line.spans.into_iter().map(|span| span.text).collect())
}

#[test]
fn other_plugins_show_a_translation() {
    let desk = Desk::new();
    let mut fake = desk.start();
    assert_eq!(fake.serves(), ["translation/v1"]);
    show(&mut fake, " ", None);
    assert!(fake.line(PEEK).is_none());
    show(&mut fake, "words", None);
    assert_eq!(shown(&fake), Some("[auto]words".to_owned()));
    show(&mut fake, "other", Some("anderes"));
    assert_eq!(shown(&fake), Some("anderes".to_owned()));
    assert_eq!(desk.asked().len(), 1);
    fake.show(&surface());
    assert!(fake.texts(&surface()).contains(&"other".to_owned()));
}
