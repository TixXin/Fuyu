use clipboard_history::{Act, History, LIST};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Button, Node};
use fuyu_plugin::{Point, Surface};
use fuyu_system_input::clipboard::{Change, Content, Kind};
use serde_json::Value;

#[allow(dead_code)]
mod support;
use support::*;

fn popup() -> Surface {
    Surface::new(Point::Window, "popup")
}

fn files(paths: &[&str]) -> Change {
    let files = paths.iter().map(|path| (*path).to_owned()).collect();
    Change { kinds: vec![Kind::Files], content: Content { files, ..Content::default() }, ..Change::default() }
}

fn says(fake: &mut Fake<History>, words: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text == words)
}

#[test]
fn an_empty_list_says_why_in_both_languages() {
    let said = [
        ("zh", "还没有剪贴记录", "没有匹配的剪贴记录", "还没有收藏剪贴记录"),
        ("en", "Nothing copied yet", "No matching entries", "No starred entries yet"),
    ];
    for (locale, all, search, favorites) in said {
        let mut world = World::new();
        let mut fake = world.fake().locale(locale).start();
        assert!(says(&mut fake, all), "{:?}", fake.texts(&page()));
        world.text(&mut fake, "words");
        assert!(!says(&mut fake, all));
        act(&mut fake, &Act::Filter, Some("favorites"));
        assert!(says(&mut fake, favorites), "{:?}", fake.texts(&page()));
        act(&mut fake, &Act::Filter, Some("all"));
        fake.type_into(&page(), "search", "nothing like it");
        assert!(says(&mut fake, search), "{:?}", fake.texts(&page()));
    }
}

#[test]
fn files_that_are_all_gone_are_marked_and_shares_are_not_looked_at() {
    for (locale, gone) in [("zh", "源文件已不在"), ("en", "Source is gone")] {
        let mut world = World::new();
        world.fs.put("C:/work/there.txt", b"words".to_vec());
        let mut fake = world.fake().locale(locale).start();
        world.copy(&mut fake, files(&["//server/share/away.txt"]));
        world.copy(&mut fake, files(&["C:/work/there.txt", "C:/work/half.txt"]));
        world.copy(&mut fake, files(&["C:/work/lost.txt"]));
        fake.show(&page());
        let marked: Vec<bool> = (0..3).map(|at| fake.row_texts(&page(), LIST, at, at + 1).iter().any(|text| text == gone)).collect();
        assert_eq!(marked, [true, false, false], "{locale}");
        world.fs.put("C:/work/lost.txt", b"back".to_vec());
        fake.hide(&page());
        fake.show(&page());
        assert!(!fake.row_texts(&page(), LIST, 0, 1).iter().any(|text| text == gone), "it is back");
    }
}

fn nameless(tree: &Value, found: &mut usize) {
    if let Ok(button) = serde_json::from_value::<Button>(tree.clone())
        && button.icon.is_some()
        && button.label.is_empty()
    {
        *found += 1;
        assert!(!button.name.trim().is_empty(), "{tree}");
    }
    match tree {
        Value::Object(fields) => fields.values().for_each(|field| nameless(field, found)),
        Value::Array(items) => items.iter().for_each(|item| nameless(item, found)),
        _ => {}
    }
}

fn look(fake: &mut Fake<History>, surface: &Surface) -> usize {
    let mut found = 0;
    let tree: Node = fake.render(surface);
    nameless(&serde_json::to_value(&tree).unwrap(), &mut found);
    if let Some(open) = &fake.plugin().screen.open {
        assert!(!open.is_empty());
        return found;
    }
    for row in fake.rows(surface, LIST, 0, 60) {
        nameless(&serde_json::to_value(&row).unwrap(), &mut found);
    }
    found
}

#[test]
fn every_icon_that_can_be_clicked_has_a_name() {
    for locale in ["zh", "en"] {
        for surface in [page(), popup()] {
            let mut world = World::new();
            let mut fake = world.fake().locale(locale).start();
            look(&mut fake, &surface);
            world.text(&mut fake, "words");
            world.copy(&mut fake, files(&["C:/work/report.pdf"]));
            let all = ids(&mut fake);
            act(&mut fake, &Act::Favorite(all[0].clone()), None);
            assert_eq!(look(&mut fake, &surface), 4, "a star and a bin on both rows");
            for id in all {
                act(&mut fake, &Act::Show(id.clone()), None);
                look(&mut fake, &surface);
                act(&mut fake, &Act::Edit(id), None);
                look(&mut fake, &surface);
                act(&mut fake, &Act::Back, None);
            }
        }
    }
}
