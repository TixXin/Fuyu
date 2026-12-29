use app_kit::{Lang, form::Control};
use gpui::{TestAppContext, VisualTestContext};

use super::{
    lock,
    source::{command, facts},
    screen::{nodes, show_with, wait},
    words,
};
use crate::{
    Command, NoKeys, NotFree, Target, Word,
    commands::{not_free, sections},
    island_keys,
    pages::SHORTCUTS,
};

fn beside(command: &Command, lang: Lang) -> String {
    let made = sections(std::slice::from_ref(command), lang);
    match &made[0].fields[0].control {
        Control::Shortcut { trouble, .. } => trouble.to_string(),
        _ => panic!("not a shortcut"),
    }
}

#[test]
fn keys_that_are_not_free_say_why_in_both_languages() {
    let mut one = command("open", "Ctrl+Shift+W");
    assert_eq!(beside(&one, Lang::En), "");
    for (why, word) in [
        (NoKeys::Taken, Word::KeysTaken),
        (NoKeys::NotAllowed, Word::KeysNotAllowed),
    ] {
        one.not_free = Some(why);
        for lang in [Lang::Zh, Lang::En] {
            assert_eq!(beside(&one, lang), word.text(lang));
        }
    }
    one.held_by = Some(words("别的", "Other"));
    assert_eq!(beside(&one, Lang::En), "These keys belong to: Other");
}

#[test]
fn only_the_keys_that_were_refused_are_called_not_free() {
    let refused = [NotFree {
        plugin: "first".into(),
        command: "open".into(),
        key: "Ctrl+Shift+W".into(),
        why: NoKeys::Taken,
    }];
    let why = |plugin, command, key| not_free(&refused, plugin, command, key);
    assert_eq!(why("first", "open", "Ctrl+Shift+W"), Some(NoKeys::Taken));
    assert_eq!(
        why("first", "open", "shift + Control + w"),
        Some(NoKeys::Taken)
    );
    assert_eq!(why("first", "open", "Ctrl+Shift+E"), None);
    assert_eq!(why("first", "close", "Ctrl+Shift+W"), None);
    assert_eq!(why("second", "open", "Ctrl+Shift+W"), None);
}

#[gpui::test]
fn the_words_go_away_once_the_keys_are_free(cx: &mut TestAppContext) {
    let mut taken = facts();
    taken.commands[0].not_free = Some(NoKeys::Taken);
    let (told, shown, cx) = show_with(cx, taken, Target::Field { page: SHORTCUTS, plugin: Some("first".into()), key: "open".into() }, 760.0);
    let said = |cx: &mut VisualTestContext| {
        let word = Word::KeysTaken.text(Lang::En);
        nodes(cx)
            .iter()
            .any(|node| node.description() == Some(word))
    };
    assert!(said(cx));
    lock(&told.facts).commands[0].not_free = None;
    shown.update_in(cx, |shown, _, cx| shown.reload(cx));
    wait(cx);
    assert!(!said(cx));
}

#[test]
fn the_keys_of_the_island_are_not_set_and_say_what_they_do_in_both_languages() {
    let made = island_keys::commands();
    assert_eq!(made.len(), 3);
    for command in made {
        assert_eq!((command.key, command.mac_key), (None, None));
        let hint = island_keys::hint(island_keys::OWNER, &command.id);
        assert!(!hint.zh.is_ascii() && !hint.en.is_empty() && hint.en.is_ascii());
        let row = Command {
            plugin: island_keys::OWNER.into(),
            plugin_title: island_keys::title(),
            id: command.id,
            title: command.title,
            hint: hint.clone(),
            key: String::new(),
            usual: String::new(),
            held_by: None,
            not_free: None,
        };
        let page = sections(std::slice::from_ref(&row), Lang::En);
        assert_eq!(page[0].title, "Island");
        assert_eq!(page[0].fields[0].help, hint.en);
    }
}
