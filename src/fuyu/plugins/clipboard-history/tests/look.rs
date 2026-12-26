use clipboard_history::{Act, History, LIST};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_data::db::{Page, Value};
use fuyu_system_input::clipboard::{Change, Content, Data, Kind};
use serde_json::{Value as Json, json};

#[allow(dead_code)]
mod support;
use support::*;

fn popup() -> Surface {
    Surface::new(Point::Window, "popup")
}

fn picture(id: &str, at: i64, extra: &Json) -> Json {
    let mut item = json!({
        "id": id, "kind": "image", "hash": id, "createdAt": at, "copiedAt": at, "preview": "",
        "image": { "width": 8, "height": 6, "byteSize": 7, "originalPath": format!("images/{id}.png"), "thumbnailPath": "" },
    });
    for (key, value) in extra.as_object().into_iter().flatten() {
        item[key] = value.clone();
    }
    item
}

fn holding(items: &[Json]) -> (World, Fake<History>) {
    let world = World::new();
    let page = |cells: Vec<String>| Page {
        columns: vec!["value".to_owned()],
        rows: cells.into_iter().map(|cell| vec![Value::Text(cell)]).collect(),
    };
    for item in items {
        let id = item["id"].as_str().unwrap();
        world.fs.put(&format!("data/test-plugin/images/{id}.png"), b"picture".to_vec());
    }
    world.db.answer(page(items.iter().map(Json::to_string).collect()));
    world.db.answer(page(vec!["upgraded".to_owned()]));
    let fake = world.fake().start();
    (world, fake)
}

fn leads(fake: &mut Fake<History>) -> Vec<(String, String)> {
    fake.rows(&page(), LIST, 0, 60)
        .into_iter()
        .map(|row| (row.id, serde_json::to_string(&row.lead).unwrap()))
        .collect()
}

fn drawn(fake: &mut Fake<History>, surface: &Surface) -> String {
    serde_json::to_string(&fake.render(surface)).unwrap()
}

fn all() -> [Json; 3] {
    [
        picture("shown", 3, &json!({})),
        picture("covered", 2, &json!({ "masked": true })),
        picture("hushed", 1, &json!({ "private": true, "favorite": true })),
    ]
}

#[test]
fn a_picture_entry_shows_its_file_in_the_row_and_in_its_detail() {
    let (_world, mut fake) = holding(&all());
    let shown = leads(&mut fake).into_iter().find(|(id, _)| id == "shown").unwrap().1;
    assert!(shown.contains("data:images/shown.png"), "{shown}");
    act(&mut fake, &Act::Show("shown".to_owned()), None);
    assert!(drawn(&mut fake, &page()).contains("data:images/shown.png"));
}

#[test]
fn a_masked_or_private_picture_is_never_shown() {
    let (_world, mut fake) = holding(&all());
    let rows = leads(&mut fake);
    for id in ["covered", "hushed"] {
        let lead = &rows.iter().find(|(row, _)| row == id).unwrap().1;
        assert!(!lead.contains("data:"), "{id} {lead}");
        act(&mut fake, &Act::Show(id.to_owned()), None);
        assert!(!drawn(&mut fake, &page()).contains("data:"), "{id}");
        act(&mut fake, &Act::Back, None);
    }
}

#[test]
fn the_card_on_the_collapsed_island_carries_no_picture() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 2, 0, 0, 0, 3, 8, 6, 0, 0, 0]);
    let blob = world.blob.put(OWN, png);
    let content = Content { image: Some(Data::Blob(blob)), ..Content::default() };
    world.copy(&mut fake, Change { kinds: vec![Kind::Image], content, ..Change::default() });
    let card = fake.trail("copied").unwrap();
    assert!(!serde_json::to_string(&card).unwrap().contains("data:"));
    assert!(leads(&mut fake)[0].1.contains("data:images/"));
}

#[test]
fn escape_closes_the_popup_at_once_and_still_empties_the_search_on_the_island() {
    let (_world, mut fake) = holding(&all());
    assert!(drawn(&mut fake, &popup()).contains("\"escape_leaves\":true"));
    assert!(!drawn(&mut fake, &page()).contains("escape_leaves"));
}
