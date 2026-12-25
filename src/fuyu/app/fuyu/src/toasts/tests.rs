use app_shell_core::arbiter::{attention::Cause, banner::Button, lane::Lane};

use super::*;

#[derive(Default)]
struct Sent(Mutex<Vec<Toast>>, Mutex<Vec<String>>);

impl Post for Arc<Sent> {
    fn show(&self, toast: Toast) {
        self.0.lock().unwrap().push(toast);
    }

    fn close(&self, id: &str) {
        self.1.lock().unwrap().push(id.to_owned());
    }

    fn finish(&self, _: Duration) {
        self.close("all");
    }
}

fn slips(lang: Lang) -> (Slips, Arc<Sent>, tempfile::TempDir) {
    under(lang, Cover::default())
}

fn under(lang: Lang, cover: Cover) -> (Slips, Arc<Sent>, tempfile::TempDir) {
    let (sent, folder) = (Arc::new(Sent::default()), tempfile::tempdir().unwrap());
    let titles = |plugin: &str| (plugin == "@a/tea").then(|| "Tea".to_owned());
    let slips = Slips::with(Box::new(Arc::clone(&sent)), Box::new(titles), Box::new(move || cover), lang, folder.path().join("made").join("fuyu.png"));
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
        assert_eq!(heard(ToastTold::Refused { id: MORE.to_owned() }), None);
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
    assert_eq!(slips.sorted(pressed(None), |plugin, id| (plugin, id) == ("@a/tea", "1")), Some(Slip::Unread { plugin: "@a/tea".into(), id: "1".into() }));
    assert_eq!(slips.sorted(pressed(None), |_, _| false), Some(pressed(None)));
    assert_eq!(slips.sorted(pressed(Some("go")), |_, _| true), Some(pressed(Some("go"))));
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
            assert_eq!(slips.sorted(up(), |_, _| false), told);
        }
    }
    slips.send(Errand::Show(banner("@a/tea", "1", "t")));
    assert_eq!(slips.sorted(up(), |_, _| false), Some(up()));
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
fn a_development_build_does_not_pass_for_the_installed_one() {
    assert_eq!(shown_name("com.tixxin.fuyu-next.dev", Lang::Zh), "浮屿 dev");
    assert_eq!(shown_name("com.tixxin.fuyu", Lang::Zh), "浮屿");
}
