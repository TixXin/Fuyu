impl World {
    fn split_search(&self, cx: &mut TestAppContext) -> (WindowHandle<Page>, WindowHandle<Page>) {
        let a = self.page(cx);
        let b = self.page(cx);
        self.calls(cx, &["left"]);
        self.reply(0, &["base"], cx);
        for page in [a, b] {
            received(page, cx, 1, &["base"]);
            type_word(page, LAYOUT, "red", cx);
        }
        advance(cx, SEARCH_SETTLES);
        self.traffic(cx, &["", "red"], &[]);
        type_word(a, LAYOUT, "blue", cx);
        advance(cx, SEARCH_SETTLES);
        self.traffic(cx, &["", "red", "blue"], &[]);
        self.calls(cx, &["left", "left", "left"]);
        (a, b)
    }
}

#[gpui::test]
fn two_windows_split_one_search_and_receive_their_own_out_of_order_results(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let (a, b) = world.split_search(cx);
        world.reply(2, &["blue choice"], cx);
        received(a, cx, 2, &["base", "blue choice"]);
        received(b, cx, 1, &["base"]);
        world.reply(1, &["red choice"], cx);
        received(a, cx, 2, &["base", "blue choice"]);
        received(b, cx, 2, &["base", "red choice"]);
        close(a, cx);
        close(b, cx);
        world.traffic(cx, &["", "red", "blue"], &[]);
        world.finish(&[]);
    }
}

#[gpui::test]
fn closing_the_last_red_waiter_only_cancels_red_once(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let (a, b) = world.split_search(cx);
        close(b, cx);
        world.traffic(cx, &["", "red", "blue"], &[1]);
        world.reply(1, &["late red"], cx);
        received(a, cx, 1, &["base"]);
        world.reply(2, &["blue choice"], cx);
        received(a, cx, 2, &["base", "blue choice"]);
        close(a, cx);
        world.traffic(cx, &["", "red", "blue"], &[1]);
        world.finish(&[]);
    }
}

#[gpui::test]
fn late_replies_from_the_previous_installation_cannot_answer_the_new_search(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::searchable(cx, kind);
        let (a, b) = world.split_search(cx);
        let before = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        world.install(cx);
        let after = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        assert_eq!(before.version, after.version);
        assert!(!Arc::ptr_eq(&before, &after));
        let new = world.page(cx);
        world.traffic(cx, &["", "red", "blue", ""], &[]);
        world.reply(3, &["replacement"], cx);
        type_word(new, LAYOUT, "red", cx);
        advance(cx, SEARCH_SETTLES);
        world.traffic(cx, &["", "red", "blue", "", "red"], &[]);
        world.reply(1, &["old red"], cx);
        world.reply(2, &["old blue"], cx);
        received(new, cx, 1, &["replacement"]);
        world.reply(4, &["fresh red"], cx);
        received(new, cx, 2, &["replacement", "fresh red"]);
        for page in [a, b, new] { close(page, cx); }
        world.traffic(cx, &["", "red", "blue", "", "red"], &[]);
        world.finish(&[]);
    }
}

#[gpui::test]
fn two_consumers_in_the_same_window_and_an_undo_read_have_independent_tickets(cx: &mut TestAppContext) {
    for kind in ["rust", "node"] {
        let world = World::new(cx, kind);
        let page = world.page(cx);
        world.calls(cx, &["left"]);
        let manifest = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        let query = lock(&world.log).calls[0].1.clone();
        let undo = world.runtime.spawn(world.kernel.settings_options_for(manifest, query));
        world.traffic(cx, &["", ""], &[]);
        let second = page.update(cx, |page, _, cx| {
            let source = page.load.state.ready().unwrap();
            let query = Query::new(&page.entries[0], "layout", &source).unwrap();
            query.start(&source, page.load.window_id(), cx)
        }).unwrap();
        world.traffic(cx, &["", "", ""], &[]);
        drop(second);
        world.traffic(cx, &["", "", ""], &[2]);
        world.reply(2, &["late"], cx);
        world.reply(1, &["allowed"], cx);
        assert_eq!(world.runtime.block_on(undo).unwrap().unwrap(), choices("layout", &["allowed"]));
        world.reply(0, &["form"], cx);
        visible(page, cx, Some(&["form"]));
        close(page, cx);
        world.traffic(cx, &["", "", ""], &[2]);
        world.finish(&[]);
    }
}
