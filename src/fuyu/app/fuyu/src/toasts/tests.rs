use app_shell_core::arbiter::{attention::Cause, banner::Button, lane::Lane};

use super::*;

#[derive(Default)]
pub(super) struct Sent(pub(super) Mutex<Vec<Toast>>, Mutex<Vec<String>>);

impl Post for Arc<Sent> {
    fn show(&self, toast: Toast) {
        self.0.lock().unwrap().push(toast);
    }

    fn close(&self, id: &str) {
        self.1.lock().unwrap().push(id.to_owned());
    }

    fn sweep(&self) {
        self.close("left behind");
    }

    fn finish(&self, _: Duration) {
        self.close("all");
    }
}

fn slips(lang: Lang) -> (Slips, Arc<Sent>, tempfile::TempDir) {
    under(lang, Cover::default())
}

fn under(lang: Lang, cover: Cover) -> (Slips, Arc<Sent>, tempfile::TempDir) {
    beneath(lang, Arc::new(Mutex::new(Some(cover))))
}

pub(super) fn beneath(lang: Lang, cover: Arc<Mutex<Option<Cover>>>) -> (Slips, Arc<Sent>, tempfile::TempDir) {
    let (sent, folder) = (Arc::new(Sent::default()), tempfile::tempdir().unwrap());
    let titles = |plugin: &str, lang| (plugin == "@a/tea").then(|| if lang == Lang::Zh { "茶" } else { "Tea" }.to_owned());
    let slips = Slips::with(Box::new(Arc::clone(&sent)), Box::new(titles), Box::new(move || *cover.lock().unwrap()), lang, folder.path().join("made").join("fuyu.png"));
    (slips, sent, folder)
}

fn banner(plugin: &str, id: &str, title: &str) -> Banner {
    Banner { plugin: plugin.into(), id: id.into(), title: title.into(), lane: Lane::NeedsYou, cause: Cause::Timer, ..Banner::default() }
}

fn titled(lang: Lang, banner: Banner) -> String {
    let (slips, sent, _folder) = slips(lang);
    slips.send(Errand::Show(banner));
    let shown = sent.0.lock().unwrap();
    shown[0].title.clone()
}

#[test]
fn the_plugin_is_named_once_and_only_when_it_has_a_name() {
    assert_eq!(titled(Lang::En, banner("@a/tea", "1", "It is ready")), "Tea · It is ready");
    assert_eq!(titled(Lang::En, banner("@a/tea", "1", "Tea is ready")), "Tea is ready");
    assert_eq!(titled(Lang::En, banner("@a/tea", "1", "")), "Tea");
    assert_eq!(titled(Lang::En, banner("@a/other", "1", "It is ready")), "It is ready");
    assert_eq!(titled(Lang::En, banner(FUYU, &ring::key("@a/tea", "cup 2"), "It is ready")), "Tea · It is ready");
    assert_eq!(titled(Lang::En, banner(FUYU, "mood", "Fuyu has reopened")), "Fuyu has reopened");
}

#[test]
fn the_rest_is_one_notification_that_brings_the_island_out() {
    for (lang, title) in [(Lang::Zh, "还有 4 条未处理的提醒"), (Lang::En, "4 more reminders are waiting")] {
        let (slips, sent, _folder) = slips(lang);
        slips.send(Errand::More { count: 4, titles: vec!["a".into(), "b".into()] });
        let shown = sent.0.lock().unwrap()[0].clone();
        assert_eq!((shown.title.as_str(), shown.body.as_str(), shown.buttons.len()), (title, "a · b", 0));
        assert_eq!(heard(ToastTold::Pressed { id: shown.id, action: None }), Some(Slip::More));
        assert_eq!(heard(ToastTold::Shown { id: MORE.to_owned() }), None);
        assert_eq!(heard(ToastTold::Refused { id: MORE.to_owned() }), Some(Slip::MoreRefused));
        slips.send(Errand::CloseMore);
        assert_eq!(*sent.1.lock().unwrap(), [MORE]);
    }
}

#[test]
fn a_press_finds_its_way_back_whatever_the_name_is() {
    let (slips, sent, _folder) = slips(Lang::En);
    let id = ring::key("@a/tea", "cup 2 of 3");
    slips.send(Errand::Show(Banner { buttons: vec![Button { action: "press done".into(), label: "Done".into(), ..Button::default() }], ..banner(FUYU, &id, "Ready") }));
    let shown = sent.0.lock().unwrap()[0].clone();
    assert_eq!((shown.buttons[0].action.as_str(), shown.buttons[0].label.as_str()), ("press done", "Done"));
    let pressed = heard(ToastTold::Pressed { id: shown.id.clone(), action: Some("press done".into()) });
    assert_eq!(pressed, Some(Slip::Pressed { plugin: FUYU.into(), id: id.clone(), action: Some("press done".into()) }));
    assert_eq!(heard(ToastTold::Shown { id: shown.id.clone() }), Some(Slip::Shown { plugin: FUYU.into(), id: id.clone() }));
    assert_eq!(heard(ToastTold::Refused { id: shown.id.clone() }), Some(Slip::Refused { plugin: FUYU.into(), id: id.clone() }));
    assert_eq!(heard(ToastTold::NeverShown { id: shown.id.clone() }), Some(Slip::NeverShown { plugin: FUYU.into(), id: id.clone() }));
    assert_eq!(heard(ToastTold::Refused { id: "something else".into() }), None);
    slips.send(Errand::Close { plugin: FUYU.into(), id });
    assert_eq!(*sent.1.lock().unwrap(), [shown.id]);
}

#[test]
fn a_click_on_words_nobody_has_seen_answers_nothing() {
    let (slips, _sent, _folder) = slips(Lang::En);
    let pressed = |action: Option<&str>| Slip::Pressed { plugin: "@a/tea".into(), id: "1".into(), action: action.map(Into::into) };
    assert_eq!(slips.sorted(pressed(None), Instant::now(), |plugin, id| (plugin, id) == ("@a/tea", "1")), Some(Slip::Unread { plugin: "@a/tea".into(), id: "1".into() }));
    assert_eq!(slips.sorted(pressed(None), Instant::now(), |_, _| false), Some(pressed(None)));
    assert_eq!(slips.sorted(pressed(Some("go")), Instant::now(), |_, _| true), Some(pressed(Some("go"))));
}

#[test]
fn what_is_put_back_makes_no_sound_does_not_pop_up_and_proves_nothing() {
    let (slips, sent, _folder) = slips(Lang::En);
    let up = || Slip::Shown { plugin: "@a/tea".into(), id: "1".into() };
    for (errand, silent, told) in [(Errand::Show(banner("@a/tea", "1", "t")), false, Some(up())), (Errand::PutBack(banner("@a/tea", "1", "t")), true, None)] {
        for errand in [errand.clone(), errand] {
            slips.send(errand);
            let shown = sent.0.lock().unwrap().pop().unwrap();
            assert_eq!((shown.title.as_str(), shown.silent, shown.passive), ("Tea · t", silent, silent));
            assert_eq!(slips.sorted(up(), Instant::now(), |_, _| false), told);
        }
    }
    slips.send(Errand::Show(banner("@a/tea", "1", "t")));
    assert_eq!(slips.sorted(up(), Instant::now(), |_, _| false), Some(up()));
}

#[test]
fn what_needs_care_is_left_to_the_island() {
    let (slips, sent, _folder) = slips(Lang::En);
    let button = |action: &str| Button { action: action.into(), label: action.into(), ..Button::default() };
    let buttons = vec![button("go"), Button { danger: true, ..button("drop") }, Button { delay_ms: 500, ..button("wait") }, Button { after_reading: true, ..button("read") }];
    slips.send(Errand::Show(Banner { buttons: buttons.clone(), ..banner("@a/tea", "1", "t") }));
    slips.send(Errand::Show(Banner { buttons, cause: Cause::NeedsAnswer, sealed: true, ..banner("@a/tea", "2", "t") }));
    let shown = sent.0.lock().unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].buttons.iter().map(|button| button.action.as_str()).collect::<Vec<_>>(), ["go"]);
}

#[test]
fn a_locked_screen_has_no_buttons_and_says_nothing_when_the_system_hides_it() {
    let secret = || Banner { body: "code 1234".into(), buttons: vec![Button { action: "go".into(), label: "Copy 1234".into(), ..Button::default() }], ..banner("@a/tea", "1", "From Ann") };
    let shown = |cover: Cover, errand: Errand| {
        let (slips, sent, _folder) = under(Lang::En, cover);
        slips.send(errand);
        let shown = sent.0.lock().unwrap()[0].clone();
        (shown.title, shown.body, shown.buttons.len())
    };
    let (open, hidden) = (Cover { locked: true, hides: false }, Cover { locked: true, hides: true });
    assert_eq!(shown(open, Errand::Show(secret())), ("Tea · From Ann".into(), "code 1234".into(), 0));
    assert_eq!(shown(hidden, Errand::Show(secret())), ("Tea".into(), "1 new reminder".into(), 0));
    assert_eq!(shown(hidden, Errand::Show(Banner { plugin: "@a/other".into(), ..secret() })).0, "Reminder");
    assert_eq!(shown(hidden, Errand::More { count: 4, titles: vec!["From Ann".into()] }), ("4 more reminders are waiting".into(), String::new(), 0));
}

fn secret(id: &str) -> Banner {
    Banner { body: "code 1234".into(), buttons: vec![Button { action: "go".into(), label: "Copy".into(), ..Button::default() }], ..banner("@a/tea", id, "From Ann") }
}

#[test]
fn what_went_out_covered_gets_its_words_and_buttons_back_without_a_sound() {
    let hidden = Cover { locked: true, hides: true };
    let cover = Arc::new(Mutex::new(Some(hidden)));
    let (slips, sent, _folder) = beneath(Lang::En, Arc::clone(&cover));
    let now = Instant::now();
    slips.send(Errand::Show(secret("1")));
    slips.send(Errand::More { count: 4, titles: vec!["From Ann".into()] });
    assert!(slips.is_covered("@a/tea", "1") && !slips.was_covered_lately("@a/tea", "1", now));
    for still in [Some(hidden), None] {
        *cover.lock().unwrap() = still;
        slips.look(false, now);
        assert_eq!(sent.0.lock().unwrap().len(), 2, "{still:?}");
    }
    *cover.lock().unwrap() = Some(Cover::default());
    slips.look(false, now);
    slips.look(false, now);
    let shown = sent.0.lock().unwrap();
    assert_eq!(shown.len(), 4);
    assert_eq!(shown[2], Toast {
        id: shown[0].id.clone(),
        title: "Tea · From Ann".into(),
        body: "code 1234".into(),
        buttons: vec![ToastButton { action: "go".into(), label: "Copy".into() }],
        silent: true,
        passive: true,
    });
    assert_eq!((shown[3].id.as_str(), shown[3].body.as_str(), shown[3].silent, shown[3].passive), (MORE, "From Ann", true, true));
    assert!(shown[..2].iter().all(|toast| !toast.passive) && !shown[0].silent);
    assert!(!slips.is_covered("@a/tea", "1"));
    assert!(slips.was_covered_lately("@a/tea", "1", now + LATELY / 2) && !slips.was_covered_lately("@a/tea", "1", now + LATELY));
    assert!(!slips.was_covered_lately("@a/tea", "2", now));
}

#[test]
fn a_covered_reminder_is_unread_until_its_words_popped_up() {
    let cover = Arc::new(Mutex::new(Some(Cover { locked: true, hides: true })));
    let (slips, sent, _folder) = beneath(Lang::En, Arc::clone(&cover));
    let begun = Instant::now();
    let up = || Slip::Shown { plugin: "@a/tea".into(), id: "1".into() };
    let pressed = || Slip::Pressed { plugin: "@a/tea".into(), id: "1".into(), action: None };
    let unread = Some(Slip::Unread { plugin: "@a/tea".into(), id: "1".into() });
    let clicked = |now| slips.sorted(pressed(), now, |_, _| false);
    slips.send(Errand::Show(secret("1")));
    assert_eq!((slips.sorted(up(), begun, |_, _| false), clicked(begun)), (None, unread.clone()));
    *cover.lock().unwrap() = Some(Cover::default());
    slips.look(true, begun);
    assert_eq!(sent.0.lock().unwrap().len(), 1);
    slips.look(false, begun);
    assert_eq!(sent.0.lock().unwrap().len(), 2);
    assert_eq!((slips.sorted(up(), begun + LATELY, |_, _| false), clicked(begun)), (None, unread));
    assert_eq!(clicked(begun + LATELY), Some(pressed()));
    slips.send(Errand::Show(secret("1")));
    assert_eq!(slips.sorted(up(), begun, |_, _| false), Some(up()));
}

#[test]
fn only_what_is_still_out_and_lost_something_is_sent_again() {
    let locked = Cover { locked: true, hides: false };
    let cover = Arc::new(Mutex::new(Some(locked)));
    let (slips, sent, _folder) = beneath(Lang::En, Arc::clone(&cover));
    slips.send(Errand::Show(banner("@a/tea", "plain", "It is ready")));
    assert!(!slips.is_covered("@a/tea", "plain"));
    *cover.lock().unwrap() = Some(Cover { hides: true, ..locked });
    for id in ["closed", "refused", "anew", "left"] {
        slips.send(Errand::Show(secret(id)));
        assert!(slips.is_covered("@a/tea", id));
    }
    slips.send(Errand::More { count: 4, titles: vec!["From Ann".into()] });
    slips.send(Errand::Close { plugin: "@a/tea".into(), id: "closed".into() });
    slips.refused("@a/tea", "refused");
    slips.more_refused();
    *cover.lock().unwrap() = Some(Cover::default());
    slips.send(Errand::Show(secret("anew")));
    let before = sent.0.lock().unwrap().len();
    slips.look(false, Instant::now());
    let again: Vec<String> = sent.0.lock().unwrap()[before..].iter().map(|toast| toast.id.clone()).collect();
    assert_eq!(again, [packed("@a/tea", "left")]);

    *cover.lock().unwrap() = Some(locked);
    slips.send(Errand::Show(secret("late")));
    slips.stop();
    *cover.lock().unwrap() = Some(Cover::default());
    slips.look(false, Instant::now());
    assert_eq!(sent.0.lock().unwrap().len(), before + 2);
}

#[test]
fn what_comes_after_a_change_of_language_is_in_the_new_one() {
    let cover = Arc::new(Mutex::new(Some(Cover::default())));
    let (slips, sent, _folder) = beneath(Lang::En, Arc::clone(&cover));
    let more = || Errand::More { count: 4, titles: vec!["a".into()] };
    slips.send(Errand::Show(banner("@a/tea", "1", "")));
    slips.send(more());
    slips.speak(Lang::Zh);
    slips.send(Errand::Show(banner("@a/tea", "2", "")));
    slips.send(more());
    let titles = |from: usize| sent.0.lock().unwrap()[from..].iter().map(|toast| toast.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(0), ["Tea", "4 more reminders are waiting", "茶", "还有 4 条未处理的提醒"]);

    let locked = Cover { locked: true, hides: true };
    *cover.lock().unwrap() = Some(locked);
    slips.send(Errand::Show(banner("@a/tea", "3", "")));
    slips.speak(Lang::En);
    *cover.lock().unwrap() = Some(Cover::default());
    slips.look(false, Instant::now());
    assert_eq!(titles(4), ["茶", "Tea"]);
}

#[test]
fn only_a_ring_that_plays_its_own_sound_is_silent() {
    let (slips, sent, _folder) = slips(Lang::En);
    slips.sounds_by_itself("@a/tea", "1", true);
    slips.send(Errand::Show(banner("@a/tea", "1", "t")));
    slips.send(Errand::Show(banner("@a/tea", "2", "t")));
    slips.sounds_by_itself("@a/tea", "1", false);
    slips.send(Errand::Show(banner("@a/tea", "1", "t")));
    assert_eq!(sent.0.lock().unwrap().iter().map(|toast| toast.silent).collect::<Vec<_>>(), [true, false, false]);
}

#[test]
fn the_picture_is_written_when_it_is_first_needed_and_nothing_goes_out_after_the_goodbye() {
    let (slips, sent, folder) = slips(Lang::En);
    let picture = folder.path().join("made").join("fuyu.png");
    assert!(!picture.exists());
    slips.send(Errand::Show(banner("@a/tea", "1", "t")));
    assert_eq!(fs::read(&picture).unwrap(), PICTURE);
    slips.stop();
    slips.send(Errand::Show(banner("@a/tea", "2", "t")));
    slips.finish();
    assert_eq!((sent.0.lock().unwrap().len(), sent.1.lock().unwrap().clone()), (1, vec!["all".to_owned()]));
}

#[test]
fn what_a_crash_left_behind_is_swept_away_but_not_on_the_way_out() {
    for (is_quiet, is_leaving, swept) in [(false, false, vec!["left behind"]), (true, false, vec!["left behind"]), (false, true, vec![])] {
        let (slips, sent, _folder) = slips(Lang::En);
        if is_leaving {
            slips.stop();
        }
        slips.look(is_quiet, Instant::now());
        slips.look(is_quiet, Instant::now());
        assert_eq!((sent.0.lock().unwrap().len(), sent.1.lock().unwrap().clone()), (0, swept.into_iter().map(str::to_owned).collect()));
    }
}

#[test]
fn a_development_build_does_not_pass_for_the_installed_one() {
    assert_eq!(shown_name("com.tixxin.fuyu-next.dev", Lang::Zh), "浮屿 dev");
    assert_eq!(shown_name("com.tixxin.fuyu", Lang::Zh), "浮屿");
}

#[test]
fn replacing_a_banner_closes_the_original_native_id_and_marks_late_presses() {
    let (slips, sent, _folder) = slips(Lang::En);
    let tell = |revision| slips.send(Errand::Show(Banner {
        revision, ..banner("@a/tea", "cup", "Ready")
    }));
    tell(1);
    tell(2);
    let shown = sent.0.lock().unwrap();
    assert_ne!(shown[0].id, shown[1].id);
    assert_eq!(sent.1.lock().unwrap().as_slice(), std::slice::from_ref(&shown[0].id));
    let late = heard(ToastTold::Pressed { id: shown[0].id.clone(), action: None });
    assert!(matches!(late, Some(Slip::Stamped { revision: 1, .. })));
}

#[test]
fn a_refused_banner_leaves_nothing_behind_and_its_next_version_still_goes_out() {
    let (slips, sent, _folder) = slips(Lang::En);
    let version = |revision| Banner { revision, ..banner("@a/tea", "cup", "Ready") };
    slips.send(Errand::PutBack(version(1)));
    assert_eq!((lock(&slips.revisions).len(), lock(&slips.unnoticed).len()), (1, 1));
    slips.refused("@a/tea", "cup");
    assert!(lock(&slips.revisions).is_empty() && lock(&slips.unnoticed).is_empty());
    slips.send(Errand::Show(version(2)));
    assert_eq!(sent.0.lock().unwrap().len(), 2);
    assert!(sent.1.lock().unwrap().is_empty());
}
