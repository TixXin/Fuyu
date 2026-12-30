use app_kit::form::SEARCH_SETTLES;

use super::search::{advance, received, type_word};

impl World {
    fn searchable(cx: &mut TestAppContext, kind: &str) -> Self {
        let world = Self::new(cx, kind);
        let fields = FIELDS.replace("options_from =", "searchable = true, options_from =");
        fs::write(world.home.path().join("sample/plugin.toml"), format!("runtime = \"{kind}\"\n{fields}")).unwrap();
        world.install(cx);
        let manifest = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        assert_eq!(manifest.runtime.as_str(), kind);
        assert!(manifest.settings[1].details().unwrap().searchable);
        world
    }

    fn first(&self, cx: &mut TestAppContext) -> WindowHandle<Page> {
        let page = self.page(cx);
        self.calls(cx, &["left"]);
        self.reply(0, &["base"], cx);
        received(page, cx, 1, &["base"]);
        page
    }

    fn traffic(&self, cx: &mut TestAppContext, words: &[&str], cancelled: &[usize]) {
        self.until(cx, |_| {
            let log = lock(&self.log);
            log.calls.len() >= words.len() && log.cancelled.len() >= cancelled.len()
        });
        let log = lock(&self.log);
        assert_eq!(log.calls.iter().map(|(_, q, _)| q.query.as_str()).collect::<Vec<_>>(), words);
        assert_eq!(log.cancelled, cancelled.iter().map(|&i| log.calls[i].0).collect::<Vec<_>>());
    }
}

#[gpui::test]
fn a_retained_form_receives_both_first_answers_and_never_sends_the_old_word(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let page = world.first(cx);
        type_word(page, LAYOUT, "red", cx);
        advance(cx, Duration::from_millis(100));
        let manifest = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        let mut entry = Entry::from_manifest(&manifest, world.kernel.settings(ID), true);
        entry.values.drafts.insert("note".into(), json!("uncommitted"));
        page.update(cx, |page, window, cx| {
            page.entries[0] = entry;
            page.load.reloaded(cx);
            page.rebuild(window, cx);
        }).unwrap();
        world.calls(cx, &["left", "left"]);
        advance(cx, SEARCH_SETTLES);
        world.reply(1, &["fresh"], cx);
        world.traffic(cx, &["", ""], &[]);
        received(page, cx, 2, &["fresh"]);
        close(page, cx);
        world.finish(&[]);
    }
}

#[gpui::test]
fn a_dependency_save_cancels_the_sent_word_and_keeps_only_the_new_base(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let page = world.first(cx);
        type_word(page, LAYOUT, "red", cx);
        advance(cx, SEARCH_SETTLES);
        world.traffic(cx, &["", "red"], &[]);
        world.write(page, "right", cx);
        world.traffic(cx, &["", "red", ""], &[1]);
        world.calls(cx, &["left", "left", "right"]);
        world.reply(2, &["right layout"], cx);
        world.reply(1, &["stale"], cx);
        received(page, cx, 2, &["right layout"]);
        close(page, cx);
        world.finish(&[json!("right")]);
    }
}

#[gpui::test]
fn the_replacement_receives_its_own_first_question_at_the_same_version(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let old = world.first(cx);
        let before = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        type_word(old, LAYOUT, "red", cx);
        advance(cx, Duration::from_millis(100));
        world.install(cx);
        let after = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        assert_eq!(before.version, after.version);
        assert!(!Arc::ptr_eq(&before, &after));
        let new = world.page(cx);
        world.calls(cx, &["left", "left"]);
        advance(cx, SEARCH_SETTLES);
        world.reply(1, &["replacement"], cx);
        world.traffic(cx, &["", ""], &[]);
        received(old, cx, 1, &["base"]);
        received(new, cx, 1, &["replacement"]);
        close(old, cx);
        close(new, cx);
        world.finish(&[]);
    }
}

#[gpui::test]
fn leaving_cancels_before_reentering_the_same_field(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let page = world.first(cx);
        type_word(page, LAYOUT, "red", cx);
        advance(cx, SEARCH_SETTLES);
        world.traffic(cx, &["", "red"], &[]);
        page.update(cx, |page, window, cx| page.go(Target::Overview, window, cx)).unwrap();
        world.traffic(cx, &["", "red"], &[1]);
        page.update(cx, |page, window, cx| page.go(Target::Plugin(ID.into()), window, cx)).unwrap();
        world.traffic(cx, &["", "red", ""], &[1]);
        world.reply(1, &["late"], cx);
        world.reply(2, &["again"], cx);
        received(page, cx, 2, &["again"]);
        close(page, cx);
        world.finish(&[]);
    }
}

#[gpui::test]
fn only_the_last_settled_word_is_delivered_after_typing_back_to_red(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let page = world.first(cx);
        for word in ["red", "blue", "red"] {
            type_word(page, LAYOUT, word, cx);
            advance(cx, Duration::from_millis(100));
        }
        page.update(cx, |page, _, cx| page.load.connect_kernel(world.kernel.clone(), cx)).unwrap();
        advance(cx, SEARCH_SETTLES);
        world.traffic(cx, &["", "red"], &[]);
        page.update(cx, |page, _, _| page.load.writing()).unwrap();
        world.kernel.set(ID, "note", Some(json!("saved"))).unwrap();
        page.update(cx, |page, window, cx| {
            page.entries[0].set_current("note", json!("saved"));
            page.load.written(true, cx);
            page.rebuild(window, cx);
        }).unwrap();
        world.until(cx, |_| !lock(&world.log).changes.is_empty());
        world.reply(1, &["found"], cx);
        world.traffic(cx, &["", "red"], &[]);
        received(page, cx, 2, &["base", "found"]);
        close(page, cx);
        world.finish(&[json!("left")]);
    }
}

#[gpui::test]
fn releasing_one_search_leaves_the_other_window_on_the_original_deadline(cx: &mut TestAppContext) {
    let world = World::searchable(cx, "node");
    let a = world.page(cx);
    let b = world.page(cx);
    world.calls(cx, &["left"]);
    world.reply(0, &["base"], cx);
    type_word(a, LAYOUT, "red", cx);
    advance(cx, SEARCH_SETTLES);
    world.traffic(cx, &["", "red"], &[]);
    advance(cx, Duration::from_secs(7) - SEARCH_SETTLES);
    type_word(b, LAYOUT, "red", cx);
    advance(cx, SEARCH_SETTLES);
    type_word(a, LAYOUT, "", cx);
    world.traffic(cx, &["", "red"], &[]);
    advance(cx, Duration::from_secs(1));
    world.traffic(cx, &["", "red"], &[1]);
    world.reply(1, &["late"], cx);
    for page in [a, b] {
        received(page, cx, 1, &["base"]);
        type_word(page, LAYOUT, "red", cx);
    }
    advance(cx, SEARCH_SETTLES);
    world.traffic(cx, &["", "red", "red"], &[1]);
    a.update(cx, |page, _, _| page.load.cancel_search()).unwrap();
    world.reply(2, &["retry"], cx);
    received(a, cx, 1, &["base"]);
    received(b, cx, 2, &["base", "retry"]);
    world.traffic(cx, &["", "red", "red"], &[1]);
    close(a, cx);
    close(b, cx);
    world.finish(&[]);
}
