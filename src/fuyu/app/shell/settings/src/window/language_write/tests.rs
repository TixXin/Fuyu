use std::{fs, sync::{Arc, mpsc}};

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme, form::Value::Text, install};
use app_shell_core::settings::Language::{self, Chinese, English, System};
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::{SettingsWindow, Work};
use crate::{
    Desk, GeneralSave::Saved, Source, Target, Word, language::KEY, pages::GENERAL,
    tests::{lock, source::{Said, Told}},
};

fn setup() -> (tempfile::TempDir, Preferences, Arc<Desk>, mpsc::Receiver<()>) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| {
        if part == KEY {
            send.send(()).unwrap();
        }
    });
    let desk = Arc::new(Desk::new(kept.clone()));
    (home, kept, desk, heard)
}

fn open(cx: &mut TestAppContext, source: Arc<dyn Source>) -> (Entity<SettingsWindow>, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let (shown, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(source, Target::Page(GENERAL), window, cx)
    });
    cx.run_until_parked();
    (shown, cx)
}

fn check(shown: &Entity<SettingsWindow>, cx: &mut VisualTestContext, choice: Language, warning: Option<Word>) {
    cx.run_until_parked();
    shown.read_with(cx, |view, cx| {
        let key = match choice {
            System => "system",
            Chinese => "zh",
            English => "en",
        };
        assert_eq!(view.language, choice);
        assert_eq!(view.form.read(cx).value(KEY), Some(Text(key.into())));
        match warning {
            Some(word) => assert!(view.problem.as_ref().unwrap().contains(word.text(view.lang))),
            None => assert!(view.problem.is_none()),
        }
    });
}

#[gpui::test]
fn a_late_choice_from_search_keeps_the_other_windows_explicit_english(cx: &mut TestAppContext) {
    let (_home, kept, desk, heard) = setup();
    let (shown, cx) = open(cx, desk.clone());
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.query = "Language".into();
        view.look_up(cx);
        let at = view.hits.iter().position(|hit| hit.field.as_deref() == Some(KEY)).unwrap();
        view.follow(at, window, cx);
        assert_eq!(view.page(), GENERAL);
        view.change(KEY, &Text("zh".into()), window, cx);
        assert_eq!(desk.set_language_from(System, English), Saved);
    }));
    check(&shown, cx, English, Some(Word::SaveConflict));
    assert_eq!(kept.get::<Language>(KEY).unwrap(), Some(English));
    assert_eq!(heard.try_iter().count(), 1);
    cx.update(|window, cx| {
        install(Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }), cx);
        window.refresh();
    });
    check(&shown, cx, English, Some(Word::SaveConflict));
    shown.read_with(cx, |view, _| assert_eq!(view.lang, Lang::Zh));
    assert!(heard.try_recv().is_err());
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(KEY, &Text("zh".into()), window, cx)));
    check(&shown, cx, Chinese, None);
    assert_eq!(heard.try_iter().count(), 1);
}

#[gpui::test]
fn rapid_changes_use_the_previous_success_even_across_a_reload(cx: &mut TestAppContext) {
    let told = Arc::new(Told::default());
    let (shown, cx) = open(cx, told.clone());
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(KEY, &Text("zh".into()), window, cx);
        view.reload(window, cx);
        view.change(KEY, &Text("zh".into()), window, cx);
        view.change(KEY, &Text("en".into()), window, cx);
        assert_eq!(view.form.read(cx).value(KEY), Some(Text("en".into())));
    }));
    check(&shown, cx, English, None);
    assert_eq!(told.take(), [Said::Language(Chinese), Said::Language(English)]);
}

#[gpui::test]
fn a_concurrent_reset_after_the_first_success_is_not_the_second_choices_baseline(cx: &mut TestAppContext) {
    let (_home, kept, desk, heard) = setup();
    let other = Desk::new(kept);
    let (shown, cx) = open(cx, desk.clone());
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(KEY, &Text("zh".into()), window, cx);
        view.send(window, cx, move |_| {
            assert_eq!(other.set_language_from(Chinese, System), Saved);
            Ok(())
        });
        view.change(KEY, &Text("en".into()), window, cx);
    }));
    check(&shown, cx, System, Some(Word::SaveConflict));
    assert_eq!(desk.language(), (System, None));
    assert_eq!(heard.try_iter().count(), 2);
}

#[gpui::test]
fn a_matching_external_choice_needs_no_write_and_cannot_authorize_another(cx: &mut TestAppContext) {
    for second in [false, true] {
        let (_home, _kept, desk, heard) = setup();
        let (shown, cx) = open(cx, desk.clone());
        cx.update(|window, cx| shown.update(cx, |view, cx| {
            view.change(KEY, &Text("zh".into()), window, cx);
            if second {
                view.change(KEY, &Text("en".into()), window, cx);
            }
            assert_eq!(desk.set_language_from(System, Chinese), Saved);
        }));
        check(&shown, cx, Chinese, second.then_some(Word::SaveConflict));
        assert_eq!(desk.language(), (Chinese, None));
        assert_eq!(heard.try_iter().count(), 1);
    }
}

#[gpui::test]
fn a_bad_key_is_not_a_missing_key_even_if_repaired_before_the_write(cx: &mut TestAppContext) {
    let (_home, kept, desk, heard) = setup();
    kept.set(KEY, &Value::Null).unwrap();
    let (shown, cx) = open(cx, desk);
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(KEY, &Text("en".into()), window, cx);
        kept.set(KEY, &System).unwrap();
    }));
    check(&shown, cx, System, Some(Word::ReadFailed));
    assert_eq!(kept.get::<Value>(KEY).unwrap(), Some(json!("system")));
    assert_eq!(heard.try_iter().count(), 2);
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(KEY, &Text("zh".into()), window, cx);
        kept.set(KEY, &json!({"system": null})).unwrap();
    }));
    check(&shown, cx, System, Some(Word::ReadFailed));
    assert_eq!(kept.get::<Value>(KEY).unwrap(), Some(json!({"system": null})));
    assert_eq!(heard.try_iter().count(), 1);
}

#[gpui::test]
fn a_failed_choice_blocks_later_input_even_if_the_other_window_fills_the_gap(cx: &mut TestAppContext) {
    let told = Arc::new(Told::default());
    let (shown, cx) = open(cx, told.clone());
    *lock(&told.refuses) = true;
    let other = told.clone();
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(KEY, &Text("zh".into()), window, cx);
        view.send(window, cx, move |_| {
            *lock(&other.refuses) = false;
            assert_eq!(other.set_language_from(System, Chinese), Saved);
            Ok(())
        });
        view.change(KEY, &Text("en".into()), window, cx);
    }));
    check(&shown, cx, Chinese, Some(Word::NotSaved));
    assert_eq!(told.take(), [Said::Language(Chinese)]);
}

#[gpui::test]
fn closing_flushes_a_draft_once_against_the_displayed_selection(cx: &mut TestAppContext) {
    let (_home, _kept, desk, heard) = setup();
    let (shown, first) = open(cx, desk.clone());
    first.update(move |window, cx| {
        shown.update(cx, |view, _| {
            view.half_typed.insert(KEY.into(), Text("zh".into()));
        });
        drop(shown);
        window.remove_window();
    });
    first.run_until_parked();
    assert_eq!(desk.language(), (Chinese, None));
    assert_eq!(heard.try_iter().count(), 1);
    let (shown, next) = open(cx, desk.clone());
    let other = desk.clone();
    next.update(move |window, cx| {
        shown.update(cx, |view, cx| {
            view.half_typed.insert(KEY.into(), Text("system".into()));
            view.change(KEY, &Text("en".into()), window, cx);
            assert_eq!(other.set_language_from(Chinese, System), Saved);
        });
        drop(shown);
        window.remove_window();
    });
    next.run_until_parked();
    let (shown, last) = open(cx, desk);
    shown.read_with(last, |view, _| {
        assert_eq!(view.language, System);
        assert!(view.problem.as_ref().unwrap().contains("Conflicting"));
    });
    assert_eq!(heard.try_iter().count(), 1);
}

#[gpui::test]
fn closing_after_a_failed_pair_keeps_one_warning_and_never_replays_the_draft(cx: &mut TestAppContext) {
    let (home, kept, desk, heard) = setup();
    let path = home.path().join("settings.json");
    let (shown, first) = open(cx, desk.clone());
    fs::create_dir(&path).unwrap();
    first.update(move |window, cx| {
        shown.update(cx, |view, cx| {
            view.change(KEY, &Text("zh".into()), window, cx);
            view.change(KEY, &Text("en".into()), window, cx);
        });
        drop(shown);
        window.remove_window();
    });
    first.run_until_parked();
    fs::remove_dir(path).unwrap();
    let (shown, next) = open(cx, desk.clone());
    shown.read_with(next, |view, _| {
        let warning = view.problem.as_ref().unwrap();
        assert_eq!(warning.matches("App language").count(), 1);
        assert!(warning.contains("Write failed") && warning.contains("not submitted"));
        assert_eq!(view.language, System);
    });
    next.update(move |window, _| {
        drop(shown);
        window.remove_window();
    });
    next.run_until_parked();
    let (shown, last) = open(cx, desk);
    check(&shown, last, System, None);
    assert!(heard.try_recv().is_err());
    assert_eq!(kept.get::<Language>(KEY).unwrap(), None);
}

#[gpui::test]
fn an_older_success_cannot_restore_its_value_on_delivery_or_on_close(cx: &mut TestAppContext) {
    let (_home, _kept, desk, heard) = setup();
    let (shown, first) = open(cx, desk.clone());
    let work = first.update(|_, cx| shown.update(cx, |view, _| {
        view.plugin_views.options.writing();
        view.language_work(&Text("zh".into()))
    }));
    let Some(Work::Language(pending)) = work else { panic!() };
    let reply = pending.save(desk.as_ref());
    assert_eq!(desk.set_language_from(Chinese, English), Saved);
    first.update(|window, cx| shown.update(cx, |view, cx| {
        view.receive_language(reply, window, cx);
    }));
    check(&shown, first, English, Some(Word::SaveConflict));
    first.update(move |window, _| {
        drop(shown);
        window.remove_window();
    });
    first.run_until_parked();
    let (shown, next) = open(cx, desk);
    shown.read_with(next, |view, _| {
        assert_eq!(view.language, English);
        assert!(view.problem.as_ref().unwrap().contains("Conflicting"));
    });
    assert_eq!(heard.try_iter().count(), 2);
}

#[gpui::test]
fn a_late_receipt_refreshes_the_already_reopened_window(cx: &mut TestAppContext) {
    let (_home, _kept, desk, heard) = setup();
    let (shown, first) = open(cx, desk.clone());
    let work = first.update(move |window, cx| {
        let work = shown.update(cx, |view, _| view.language_work(&Text("zh".into())));
        drop(shown);
        window.remove_window();
        work
    });
    first.run_until_parked();
    let (shown, next) = open(cx, desk.clone());
    let Some(Work::Language(pending)) = work else { panic!() };
    assert_eq!(desk.set_language_from(System, English), Saved);
    drop(pending.save(desk.as_ref()));
    next.run_until_parked();
    shown.read_with(next, |view, _| {
        assert_eq!(view.language, English);
        assert!(view.problem.as_ref().unwrap().contains("Conflicting"));
    });
    assert_eq!(heard.try_iter().count(), 1);
}

#[gpui::test]
fn changing_the_effective_language_does_not_pin_a_system_choice(cx: &mut TestAppContext) {
    let (_home, kept, desk, heard) = setup();
    let (shown, cx) = open(cx, desk);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(KEY, &Text("system".into()), window, cx));
        install(Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }), cx);
        window.refresh();
    });
    check(&shown, cx, System, None);
    assert_eq!(kept.get::<Language>(KEY).unwrap(), None);
    assert!(heard.try_recv().is_err());
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(KEY, &Text("zh".into()), window, cx)));
    check(&shown, cx, Chinese, None);
    assert_eq!(heard.try_iter().count(), 1);
}

#[gpui::test]
fn redrawing_a_pending_choice_in_another_language_cannot_rebase_it(cx: &mut TestAppContext) {
    let (_home, _kept, desk, heard) = setup();
    let (shown, cx) = open(cx, desk.clone());
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(KEY, &Text("en".into()), window, cx);
        assert_eq!(desk.set_language_from(System, Chinese), Saved);
        view.lang = Lang::Zh;
        view.follow_language(window, cx);
        assert_eq!(view.form.read(cx).value(KEY), Some(Text("en".into())));
    }));
    check(&shown, cx, Chinese, Some(Word::SaveConflict));
    assert_eq!(desk.language(), (Chinese, None));
    assert_eq!(heard.try_iter().count(), 1);
}
