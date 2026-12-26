use fuyu_contracts_plugins::commands::Plugin;
use fuyu_contracts_search::source::{Asks, Change, Found, Item, Items, MAX_ITEMS, MAX_SOURCES, MAX_TEXT, STALE, Source, Who};
use fuyu_plugin::Failure;
use fuyu_system_data::text::Spelling;
use search::book::Book;
use search::icons::{Icons, MOST};
use search::matching::{Wanted, Word};
use search::mine::{Fallback, Fallbacks, MAX_PINS, MAX_USES, Pin, Pins, Place, Uses, web_address};
use search::rank::{rank, read};
use search::serve::short;

fn spelled(text: &str) -> Spelling {
    let syllables = |text: &str| -> Vec<&'static str> {
        let known = [
            ('微', "wei"), ('信', "xin"), ('打', "da"), ('开', "kai"), ('设', "she"), ('置', "zhi"), ('系', "xi"),
            ('统', "tong"), ('音', "yin"), ('乐', "yue"), ('周', "zhou"), ('报', "bao"),
        ];
        text.chars().filter_map(|one| known.iter().find(|(han, _)| *han == one)).map(|(_, syllable)| *syllable).collect()
    };
    let all = syllables(text);
    Spelling { full: all.concat(), initials: all.iter().map(|syllable| &syllable[..1]).collect() }
}

fn score(text: &str, title: &str) -> f64 {
    Wanted::new(text).score(&Word::new(title, &spelled(title)))
}

fn source(id: &str, order: i32) -> Source {
    Source { id: id.into(), title: id.into(), order, ..Source::default() }
}

fn put(book: &mut Book, plugin: &str, source: &str, mark: &str, items: Vec<Item>) {
    let order = book.order_put(plugin, Items { source: source.into(), mark: mark.into(), items }).expect("registered");
    let words = order.unknown.iter().map(|text| spelled(text)).collect();
    book.fill(order, Some(words)).expect("kept");
}

fn book() -> Book {
    let mut book = Book::default();
    for (plugin, id, order) in [("@a/apps", "apps", 10), ("@a/commands", "commands", 40)] {
        book.register(plugin, source(id, order)).expect("allowed");
    }
    book
}

fn found(book: &Book, text: &str) -> Vec<String> {
    let shown = rank(book, &read(book, text), &[], 0, 8);
    shown.into_iter().map(|shown| shown.place.id).collect()
}

fn place(plugin: &str, source: &str, id: &str) -> Place {
    Place::new(&Who::new(plugin, source), id)
}

#[test]
fn text_is_matched_in_the_order_of_the_old_search() {
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    close(score("微信", "微信"), 1.0);
    close(score(" Vis ", "Visual Studio Code"), 0.9);
    close(score("vsc", "Visual Studio Code"), 0.8);
    close(score("gh", "openGitHub"), 0.6 - 0.2);
    close(score("ogh", "openGitHub"), 0.8);
    close(score("wx", "微信"), 0.8);
    close(score("weix", "微信"), 0.75);
    close(score("wei xin", "微信"), 0.75);
    close(score("studio", "Visual Studio Code"), 0.6);
    close(score("xin", "微信"), 0.55);
    close(score("code visual", "Visual Studio Code"), 0.5);
    close(score("vlcd", "Visual Studio Code"), 0.4);
    close(score("zz", "微信"), 0.0);
    close(score("微信x", "微信"), 0.0);
    close(score("x", "微信"), 0.0);
    close(score("wxin", "微信"), 0.0);
}

#[test]
fn mixed_titles_are_found_by_their_chinese_and_by_their_letters() {
    for text in ["qq", "yy", "yinyue", "qq音乐", "音乐"] {
        assert!(score(text, "QQ音乐") > 0.5, "{text}");
    }
}

#[test]
fn a_better_match_wins_and_the_same_thing_shows_once_and_what_is_used_climbs() {
    let mut book = book();
    let same = |id: &str, title: &str| Item { same_as: "/apps/settings".into(), ..Item::new(id, title) };
    put(&mut book, "@a/commands", "commands", "", vec![Item::new("c", "打开设置")]);
    put(&mut book, "@a/apps", "apps", "", vec![same("a", "设置"), same("b", "系统设置")]);
    assert_eq!(found(&book, "shezhi"), ["a", "c"]);
    for _ in 0..10 {
        book.uses.note(&place("@a/commands", "commands", "c"), 0);
    }
    assert_eq!(found(&book, "shezhi"), ["c", "a"]);
}

#[test]
fn an_empty_box_lists_what_was_used_lately() {
    let mut book = book();
    put(&mut book, "@a/apps", "apps", "", vec![Item::new("a", "A"), Item::new("b", "B"), Item::new("c", "C")]);
    for (id, at) in [("a", 1), ("b", 2), ("a", 3), ("gone", 4)] {
        book.uses.note(&place("@a/apps", "apps", id), at);
    }
    assert_eq!(found(&book, "  "), ["a", "b"]);
}

#[test]
fn eight_are_shown_and_words_count_less_than_titles() {
    let mut book = book();
    let word = Item { words: vec!["report".into()], ..Item::new("word", "Zed") };
    let mut items = vec![word, Item::new("title", "Report")];
    items.extend((0..30).map(|at| Item::new(format!("n{at}"), format!("My report {at}"))));
    put(&mut book, "@a/apps", "apps", "", items);
    let shown = found(&book, "report");
    assert_eq!(shown.len(), 8);
    assert_eq!(shown[..2], ["title", "word"]);
}

#[test]
fn a_keyword_searches_one_source_or_lists_its_items() {
    let mut book = book();
    book.register("@a/files", Source { keyword: "f".into(), ..source("files", 70) }).expect("allowed");
    book.register("@b/other", Source { keyword: "f".into(), ..source("other", 1) }).expect("allowed");
    put(&mut book, "@a/files", "files", "", vec![Item::new("r", "report")]);
    put(&mut book, "@b/other", "other", "", vec![Item::new("o", "report")]);
    put(&mut book, "@a/apps", "apps", "", vec![Item { keyword: "WT".into(), ..Item::new("w", "Weather") }]);
    assert_eq!(found(&book, "f  report "), ["r"]);
    assert_eq!(found(&book, "F "), Vec::<String>::new());
    assert_eq!(found(&book, "wt now"), ["w"]);
    let taken: Vec<bool> = book.sources.iter().map(|kept| book.has_keyword(kept)).collect();
    assert_eq!(taken, [false, false, true, false]);
    book.set_plugins(vec![Plugin { id: "@b/other".into(), title: String::new(), on: true }], 0);
    assert_eq!(found(&book, "f report"), ["o"]);
}

#[test]
fn a_list_changes_step_by_step_and_known_words_are_not_spelled_again() {
    let mut book = book();
    put(&mut book, "@a/apps", "apps", "1", vec![Item::new("a", "微信"), Item::new("b", "音乐"), Item::new("a", "again")]);
    let change = |was: &str| Change {
        source: "apps".into(),
        was: was.into(),
        mark: "2".into(),
        put: vec![Item::new("a", "微信"), Item::new("c", "设置")],
        gone: vec!["b".into()],
    };
    assert!(book.order_change("@a/apps", change("0")).is_err_and(|failure| failure.is(STALE)));
    assert!(book.order_change("@a/none", change("1")).is_err_and(|failure| failure.is(Failure::NOT_FOUND)));
    let order = book.order_change("@a/apps", change("1")).expect("the marks fit");
    assert_eq!(order.unknown, ["设置"]);
    let held = book.fill(order, Some(vec![spelled("设置")])).expect("kept");
    assert_eq!((held.mark.as_str(), held.count), ("2", 2));
    assert_eq!(found(&book, "wx"), ["a"]);
    assert_eq!(found(&book, "sz"), ["c"]);
    assert!(found(&book, "yinyue").is_empty());
}

#[test]
fn an_older_list_that_is_ready_last_does_not_come_back() {
    let mut book = book();
    let items = |id: &str, title: &str| Items { source: "apps".into(), mark: id.into(), items: vec![Item::new(id, title)] };
    let old = book.order_put("@a/apps", items("old", "微信")).expect("registered");
    let new = book.order_put("@a/apps", items("new", "wechat")).expect("registered");
    book.fill(new, None).expect("kept");
    let held = book.fill(old, Some(vec![spelled("微信")])).expect("answered");
    assert_eq!(held.mark, "new");
    assert_eq!(book.sources[0].entries[0].item.id, "new");
}

#[test]
fn a_list_whose_pinyin_is_missing_is_asked_for_again() {
    let mut book = book();
    let items = Items { source: "apps".into(), mark: "1".into(), items: vec![Item::new("a", "微信")] };
    let order = book.order_put("@a/apps", items).expect("registered");
    assert_eq!(book.fill(order, None).map(|held| held.mark), Ok(String::new()));
    assert_eq!(found(&book, "微"), ["a"]);
}

#[test]
fn sources_of_a_plugin_that_is_off_hide_and_of_one_that_is_gone_leave() {
    let mut book = book();
    put(&mut book, "@a/apps", "apps", "", vec![Item::new("a", "Notes")]);
    put(&mut book, "@a/commands", "commands", "", vec![Item::new("c", "Notes")]);
    let plugin = |id: &str, on: bool| Plugin { id: id.into(), title: String::new(), on };
    let early = book.number();
    book.register("@a/new", source("new", 5)).expect("allowed");
    book.set_plugins(vec![plugin("@a/apps", false)], early);
    assert_eq!(found(&book, "notes"), Vec::<String>::new());
    let left: Vec<&str> = book.sources.iter().map(|kept| kept.source.id.as_str()).collect();
    assert_eq!(left, ["apps", "new"]);
    book.set_plugins(vec![plugin("@a/apps", true)], early);
    assert_eq!(found(&book, "notes"), ["a"]);
}

#[test]
fn only_sources_that_answer_are_asked_and_late_answers_are_refused() {
    let mut book = book();
    let asks = |min_chars, wait_ms| Some(Asks { min_chars, wait_ms });
    book.register("@a/files", Source { asks: asks(2, 9_000), ..source("files", 1) }).expect("allowed");
    book.register("@a/sums", Source { asks: asks(0, 0), ..source("sums", 2) }).expect("allowed");
    let one = book.begin("r", None).expect("somebody is asked");
    assert_eq!(book.questions[&one].pending, [(Who::new("@a/sums", "sums"), 800)]);
    let two = book.begin("re", None).expect("somebody is asked");
    assert_eq!(book.questions[&two].pending.iter().map(|(_, wait)| *wait).collect::<Vec<_>>(), [3_000, 800]);
    book.questions.get_mut(&two).expect("open").asked = true;
    book.late(two, 800);
    let sums = Who::new("@a/sums", "sums");
    assert!(!book.answer(two, &sums, Vec::new(), None));
    assert_eq!(book.find(&sums).and_then(|kept| kept.problem.clone()).as_deref(), Some("timeout"));
    let files = Who::new("@a/files", "files");
    let many = (0..40).map(|at| Found::new(Item::new(format!("{at}"), "report"), 0.6)).collect();
    assert!(book.answer(two, &files, many, None));
    let question = &book.questions[&two];
    assert!(!question.is_open());
    assert_eq!(question.found[0].1.len(), 20);
    assert!(book.begin("", None).is_none());
}

#[test]
fn nine_things_can_be_pinned_and_moved() {
    let mut pins = Pins::default();
    let pin = |id: &str, title: &str| Pin { title: title.into(), ..Pin::of(place("@a/apps", "apps", id), &Item::default(), 7) };
    for at in 0..MAX_PINS {
        assert!(pins.put(pin(&format!("p{at}"), "x")));
    }
    assert!(!pins.put(pin("more", "x")));
    assert!(pins.put(Pin { at: 99, ..pin("p2", "new name") }));
    assert_eq!((pins.0[2].title.as_str(), pins.0[2].at), ("new name", 7));
    pins.shift(&place("@a/apps", "apps", "p2"), true);
    pins.shift(&place("@a/apps", "apps", "p0"), true);
    pins.shift(&place("@a/apps", "apps", "p8"), false);
    let ids: Vec<&str> = pins.0.iter().take(3).map(|pin| pin.place.id.as_str()).collect();
    assert_eq!(ids, ["p0", "p2", "p1"]);
    assert_eq!(Pins::read(&pins.write()), pins);
    assert_eq!(Pins::read("broken"), Pins::default());
}

#[test]
fn icons_not_seen_for_longest_are_let_go_when_there_are_too_many() {
    let mut icons = Icons::default();
    let path = |at: usize| format!("C:/{at}.lnk");
    let first = [path(0)];
    for at in 0..MOST {
        assert_eq!(icons.next(&[path(at)]), [path(at)]);
        assert!(icons.keep(0, path(at), Some(at as u64), &[path(at)]).is_empty());
    }
    assert!(icons.next(&first).is_empty());
    let seen = [path(MOST), path(1)];
    assert_eq!(icons.next(&seen), [path(MOST)]);
    assert_eq!(icons.keep(0, path(MOST), Some(900), &seen), [2]);
    assert_eq!((icons.of(&path(0)), icons.of(&path(1)), icons.of(&path(2))), (Some(0), Some(1), None));
    assert_eq!(icons.clear().len(), MOST);
    assert_eq!(icons.keep(0, path(5), Some(901), &[]), [901]);
}

#[test]
fn only_the_newest_uses_are_kept() {
    let mut uses = Uses::default();
    let count = i64::try_from(MAX_USES).expect("small") + 5;
    for at in 0..count {
        uses.note(&place("@a/apps", "apps", &at.to_string()), at);
    }
    let read = Uses::read(&uses.write());
    assert_eq!(read, uses);
    let kept = read.of(&Who::new("@a/apps", "apps")).expect("kept");
    assert_eq!(kept.len(), MAX_USES);
    assert!(!kept.contains_key("4") && kept.contains_key("5"));
}

#[test]
fn the_web_is_the_last_resort_and_addresses_are_safe() {
    assert_eq!(web_address("https://a.b/?q={{query}}", " 天气 &x"), "https://a.b/?q=%E5%A4%A9%E6%B0%94%20%26x");
    assert_eq!(web_address("https://a.b/find", "x"), "https://a.b/find?q=x");
    assert!(web_address("javascript:alert(1)", "x").starts_with("https://www.bing.com/search?q=x"));
    let mut resorts = Fallbacks::default();
    assert_eq!(resorts.write(), "");
    assert_eq!(resorts.toggle(place("@a/apps", "apps", "a"), &Item::new("a", "A")), Some(true));
    let kept = Fallbacks::read(&resorts.write());
    assert_eq!(kept.list(), resorts.list());
    assert_eq!(resorts.toggle(place("@a/apps", "apps", "a"), &Item::new("a", "A")), Some(false));
    assert!(resorts.remove("builtin:web").is_some());
    assert!(Fallbacks::read(&resorts.write()).list().is_empty());
    resorts.restore();
    assert!(matches!(&resorts.list()[..], [Fallback::Builtin { id }] if id == "web"));
    let strange = r#"[{"kind":"url","id":"x","title":"X","template":"file:///c"},{"kind":"other"},{"kind":"builtin","id":"ask"}]"#;
    assert_eq!(Fallbacks::read(strange).list().len(), 1);
}

#[test]
fn a_full_list_of_fallbacks_takes_no_more_and_says_so() {
    let mut resorts = Fallbacks::default();
    let item = Item::new("a", "A");
    let mut toggle = |at: usize| resorts.toggle(place("@a/apps", "apps", &at.to_string()), &item);
    assert!((1..20).all(|at| toggle(at) == Some(true)), "the web is one of the twenty");
    assert_eq!(toggle(20), None);
    assert_eq!(toggle(1), Some(false));
    assert_eq!(toggle(20), Some(true));
}

#[test]
fn a_source_that_sends_too_much_is_cut_short() {
    let mut book = book();
    let items = (0..=MAX_ITEMS).map(|at| Item::new(at.to_string(), format!("item {at}"))).collect();
    put(&mut book, "@a/apps", "apps", "1", items);
    assert_eq!(book.sources[0].entries.len(), MAX_ITEMS);
    for at in 1..MAX_SOURCES {
        book.register("@a/apps", source(&format!("more-{at}"), 0)).expect("allowed");
    }
    assert!(book.register("@a/apps", source("one-more", 0)).is_err());
    assert!(book.register("@a/commands", source("more", 0)).is_ok());
    assert_eq!(short(&"字 ".repeat(MAX_TEXT)).chars().count(), MAX_TEXT);
}

#[test]
fn apps_the_launcher_leaves_out_are_not_found_here_either() {
    let mut book = book();
    let same = |title: &str| Item { same_as: title.to_lowercase(), ..Item::new(title, title) };
    book.register("@fuyu/launcher", source("apps", 1)).expect("allowed");
    book.register("@fuyu/search", source("apps", 10)).expect("allowed");
    put(&mut book, "@fuyu/search", "apps", "", vec![same("Paint"), same("Painter")]);
    for title in ["Paint", "Painter"] {
        book.uses.note(&place("@fuyu/search", "apps", title), 1);
    }
    let all = ["Paint", "Painter"];
    assert_eq!((found(&book, "pain"), found(&book, "").len()), (all.map(str::to_owned).to_vec(), 2));

    put(&mut book, "@fuyu/launcher", "apps", "", vec![same("Painter")]);
    let shown = rank(&book, &read(&book, "pain"), &[], 0, 8);
    let shown: Vec<_> = shown.into_iter().map(|one| (one.place.who.plugin, one.place.id)).collect();
    assert_eq!(shown, [("@fuyu/search".to_owned(), "Painter".to_owned())]);
    assert_eq!(found(&book, ""), ["Painter"]);

    let plugin = |id: &str, on| Plugin { id: id.into(), title: String::new(), on };
    book.set_plugins(vec![plugin("@fuyu/launcher", false)], 0);
    assert_eq!(found(&book, "pain"), all);
}
