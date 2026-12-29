use std::{path::PathBuf, sync::Arc};

use app_kernel::{Preferences, Status, Why};
use app_kit::{Lang, Spec, Theme, install};
use gpui::{KeyUpEvent, Keystroke, Role, TestAppContext, VisualTestContext};

use super::{
    lock,
    source::{Said, card, facts},
    screen::{has, nodes, press, show_with, wait}};
use crate::{
    Answer, Desk, Facts, Helper, Level, Reopen, Safe, Source, Step, Target, Trouble, Word,
    pages::{TROUBLE}};

fn with(trouble: Trouble) -> Facts {
    Facts { trouble, ..facts() }
}

fn safe(level: Level, crashed: bool) -> Facts {
    with(Trouble {
        safe: Some(Safe { level, crashed }),
        is_running: true,
        step: None,
    })
}

fn is_enabled(cx: &mut VisualTestContext, name: &str) -> bool {
    let all = nodes(cx);
    let button = all
        .iter()
        .find(|node| node.role() == Role::Button && node.label() == Some(name));
    !button.expect("the button").is_disabled()
}

#[gpui::test]
fn it_says_how_fuyu_was_opened_and_opens_it_the_other_way(cx: &mut TestAppContext) {
    let page = Target::Page(TROUBLE);
    let (told, _, cx) = show_with(cx, facts(), page, 980.0);
    assert!(has(cx, "Fuyu opened normally") && !has(cx, "Open normally"));
    press(cx, Role::Button, "Safe mode (official only)");
    assert_eq!(told.take(), [Said::Reopen(Reopen::Safe(Level::Official))]);
    press(cx, Role::Button, "Safe mode (no plugins)");
    assert_eq!(told.take(), [Said::Reopen(Reopen::Safe(Level::Nothing))]);
}

#[gpui::test]
fn safe_mode_says_what_is_off_and_why(cx: &mut TestAppContext) {
    let page = || Target::Page(TROUBLE);
    let (told, shown, cx) = show_with(cx, safe(Level::Official, true), page(), 980.0);
    assert!(has(cx, Word::ModeOfficial.text(Lang::En)));
    assert!(has(cx, Word::ModeCrashed.text(Lang::En)));
    assert!(has(cx, "Safe mode (no plugins)") && !has(cx, "Safe mode (official only)"));
    press(cx, Role::Button, "Open normally");
    assert_eq!(told.take(), [Said::Reopen(Reopen::Usual)]);
    *lock(&told.facts) = safe(Level::Nothing, false);
    cx.update(|_, cx| shown.update(cx, |shown, cx| shown.reload(cx)));
    cx.run_until_parked();
    assert!(has(cx, Word::ModeNothing.text(Lang::En)));
    assert!(has(cx, Word::ModeAsked.text(Lang::En)));
    assert!(has(cx, "Safe mode (official only)") && !has(cx, "Safe mode (no plugins)"));
    press(cx, Role::Button, "Safe mode (official only)");
    assert_eq!(told.take(), [Said::Reopen(Reopen::Safe(Level::Official))]);
}

#[gpui::test]
fn the_search_asks_step_by_step_and_names_the_plugin(cx: &mut TestAppContext) {
    let (told, shown, cx) = show_with(cx, facts(), Target::Page(TROUBLE), 980.0);
    lock(&told.answers).extend([
        Answer::Looking,
        Answer::Looking,
        Answer::Found("second".into()),
    ]);
    press(cx, Role::Button, "Start");
    assert!(has(cx, &Word::FindStep.text(Lang::En).replace("{}", "1")));
    press(cx, Role::Button, "It is gone");
    assert!(has(cx, &Word::FindStep.text(Lang::En).replace("{}", "2")));
    press(cx, Role::Button, "Still there");
    assert!(has(cx, "Found it: second. It has been turned off"));
    let steps = [Step::Begin, Step::Gone, Step::StillThere].map(Said::Search);
    assert_eq!(told.take(), steps);
    press(cx, Role::Button, "Go to the plugins");
    assert_eq!(shown.read_with(cx, |shown, _| shown.shown_page()), "plugin:second");
}

#[gpui::test]
fn a_search_left_open_goes_on_and_can_be_given_up(cx: &mut TestAppContext) {
    let mut kept = safe(Level::Nothing, true);
    kept.trouble.step = Some(3);
    let (told, _, cx) = show_with(cx, kept, Target::Page(TROUBLE), 980.0);
    assert!(has(cx, &Word::FindStep.text(Lang::En).replace("{}", "3")));
    assert!(has(cx, Word::FindInSafe.text(Lang::En)));
    lock(&told.answers).push_back(Answer::Stopped);
    press(cx, Role::Button, "Stop searching");
    assert_eq!(told.take(), [Said::Search(Step::Stop)]);
    assert!(has(cx, "Start") && !has(cx, "Stop searching"));
}

#[gpui::test]
fn a_step_that_failed_is_said_and_asked_again(cx: &mut TestAppContext) {
    let mut kept = facts();
    kept.trouble.step = Some(2);
    let (told, _, cx) = show_with(cx, kept, Target::Page(TROUBLE), 980.0);
    *lock(&told.refuses) = true;
    press(cx, Role::Button, "Still there");
    assert!(has(cx, "It did not work. The disk is full"));
    assert!(is_enabled(cx, "Still there"));
    assert!(has(cx, &Word::FindStep.text(Lang::En).replace("{}", "2")));
}

#[gpui::test]
fn when_no_plugin_causes_it_that_is_said(cx: &mut TestAppContext) {
    let (told, _, cx) = show_with(cx, facts(), Target::Page(TROUBLE), 980.0);
    lock(&told.answers).extend([Answer::Looking, Answer::NoPlugin]);
    press(cx, Role::Button, "Start");
    press(cx, Role::Button, "Still there");
    assert!(has(cx, Word::FindNoPlugin.text(Lang::En)));
    assert!(is_enabled(cx, "Search again"));
}

#[gpui::test]
fn safe_mode_blocks_starting_a_search_and_active_steps_list_paused_plugins(cx: &mut TestAppContext) {
    let off = |why| Status::Off { why };
    let mut kept = safe(Level::Nothing, false);
    kept.cards = vec![card("first", off(Some(Why::User)))];
    let (told, shown, cx) = show_with(cx, kept, Target::Page(TROUBLE), 980.0);
    assert!(has(cx, Word::FindNothingOn.text(Lang::En)) && !has(cx, "Start"));
    lock(&told.facts).cards = vec![card("first", off(Some(Why::Paused)))];
    cx.update(|_, cx| shown.update(cx, |shown, cx| shown.reload(cx)));
    cx.run_until_parked();
    assert!(!is_enabled(cx, "Start"));
    *lock(&told.facts) = with(Trouble { safe: None, is_running: true, step: Some(1) });
    lock(&told.facts).cards = vec![card("first", off(Some(Why::Paused)))];
    cx.update(|_, cx| shown.update(cx, |shown, cx| shown.reload(cx)));
    cx.run_until_parked();
    assert!(has(cx, "Paused this round: first"));
}

#[gpui::test]
fn exactly_what_is_shown_is_copied(cx: &mut TestAppContext) {
    let (told, _, cx) = show_with(cx, facts(), Target::Page(TROUBLE), 980.0);
    *lock(&told.copies) = true;
    assert!(has(cx, "- Fuyu 0.5.0"));
    press(cx, Role::Button, "Copy");
    assert_eq!(told.take(), [Said::Copied("- Fuyu 0.5.0".into())]);
    assert!(has(cx, "Copied"));
    press(cx, Role::Switch, "Include what plugins touched");
    let more = "- Fuyu 0.5.0\n@a/tea touched";
    assert!(has(cx, more) && !has(cx, "Copied"));
    wait(cx);
    press(cx, Role::Button, "Copy");
    assert_eq!(told.take(), [Said::Copied(more.into())]);
    *lock(&told.copies) = false;
    press(cx, Role::Switch, "Include what plugins touched");
    wait(cx);
    press(cx, Role::Button, "Copy");
    let there = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(there.as_deref(), Some("- Fuyu 0.5.0"));
    assert!(has(cx, "Copied to the standard clipboard; could not mark it as unrecorded"));
}

#[gpui::test]
fn without_plugins_the_page_still_reads_copies_and_reopens(cx: &mut TestAppContext) {
    let (told, _, cx) = show_with(cx, Facts::default(), Target::Page(TROUBLE), 980.0);
    assert!(has(cx, Word::PluginsNotRunning.text(Lang::En)));
    assert!(has(cx, "- Fuyu 0.5.0") && !has(cx, "Start"));
    press(cx, Role::Button, "Reopen");
    assert_eq!(told.take(), [Said::Reopen(Reopen::Usual)]);
}

#[gpui::test]
fn searching_the_settings_finds_its_parts_in_either_language(cx: &mut TestAppContext) {
    for word in ["安全模式", "diagnostics", "诊断"] {
        let (_, shown, cx) = show_with(cx, facts(), Target::Overview, 980.0);
        cx.simulate_keystrokes("secondary-f");
        cx.simulate_input(word);
        wait(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            shown.read_with(cx, |shown, _| shown.shown_page()),
            TROUBLE,
            "{word}"
        );
    }
}

#[gpui::test]
fn every_state_fits_the_narrowest_window_in_both_languages(cx: &mut TestAppContext) {
    let looking = |step| {
        let mut made = safe(Level::Official, true);
        made.trouble.step = step;
        made
    };
    let states = [
        facts(),
        Facts::default(),
        looking(None),
        looking(Some(12)),
        safe(Level::Nothing, false),
    ];
    for state in states {
        let (_, _, cx) = show_with(cx, state, Target::Page(TROUBLE), 480.0);
        for lang in [Lang::En, Lang::Zh] {
            let spec = Spec {
                lang,
                ..Spec::default()
            };
            cx.update(|window, cx| {
                install(Theme::new(&spec), cx);
                window.refresh();
            });
            cx.run_until_parked();
            assert!(has(cx, Word::Diagnostics.text(lang)));
            let wide = cx.update(|window, _| f64::from(window.scale_factor())) * 480.0;
            for node in nodes(cx) {
                let right = node.bounds().map_or(0.0, |bounds| bounds.x1);
                assert!(right <= wide + 1.0, "{:?} ends at {right}", node.label());
            }
        }
    }
}

#[gpui::test]
fn the_report_is_read_with_the_keyboard_alone(cx: &mut TestAppContext) {
    let (told, _, cx) = show_with(cx, facts(), Target::Page(TROUBLE), 980.0);
    *lock(&told.copies) = true;
    let mut pressed = false;
    for _ in 0..60 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        let on_copy = cx.update(|window, _| {
            window.last_a11y_tree_update().is_some_and(|tree| {
                let focus = tree.focus;
                let mut nodes = tree.nodes.iter();
                nodes.any(|(id, node)| *id == focus && node.label() == Some("Copy"))
            })
        });
        if on_copy {
            cx.simulate_keystrokes("enter");
            let keystroke = Keystroke::parse("enter").expect("a key");
            cx.simulate_event(KeyUpEvent { keystroke });
            cx.run_until_parked();
            pressed = true;
            break;
        }
    }
    assert!(pressed, "Tab never reached the button");
    assert_eq!(told.take(), [Said::Copied("- Fuyu 0.5.0".into())]);
}

struct Copy(PathBuf);

impl Helper for Copy {
    fn safe(&self) -> Option<Safe> {
        Some(Safe {
            level: Level::Official,
            crashed: true,
        })
    }

    fn version(&self) -> String {
        "0.5.0".into()
    }

    fn log(&self) -> PathBuf {
        self.0.clone()
    }

    fn reopen(&self, _: Reopen) {}

    fn copy_unrecorded(&self, _: &str) -> bool {
        false
    }
}

#[gpui::test]
async fn the_desk_reports_before_the_plugins_run(_: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("fuyu-trouble-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let log = folder.join("fuyu.log");
    std::fs::write(&log, "cannot start token=abc123\n").unwrap();
    let desk = Desk::new(Preferences::open(folder.join("settings.json")).0);
    assert!(desk.reopen(Reopen::Safe(Level::Official)).is_err());
    desk.helper_ready(Arc::new(Copy(log)));
    assert!(desk.reopen(Reopen::Safe(Level::Official)).is_ok());
    assert!(desk.reopen(Reopen::Safe(Level::Nothing)).is_ok());
    let trouble = desk.facts().trouble;
    assert!(trouble.safe.is_some() && !trouble.is_running);
    assert!(desk.search(Step::Begin).await.is_err());
    let report = desk.report(true).await;
    assert!(report.contains("Fuyu 0.5.0") && report.contains("cannot start"));
    assert!(!report.contains("abc123"), "{report}");
    std::fs::remove_dir_all(&folder).unwrap();
}
