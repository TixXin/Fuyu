use super::*;
use crate::desktop::host::DragGuard;

#[derive(Default)]
struct Source {
    installed: Cell<Option<u32>>,
    queries: Cell<usize>,
}

impl Source {
    fn current(&self) -> Option<u32> {
        self.queries.set(self.queries.get() + 1);
        self.installed.get()
    }
}

struct Host {
    heard: Rc<Heard>,
    desktop: gpui::EntityId,
    source: Rc<Source>,
}

impl DesktopHost for Host {
    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement {
        self.heard.widget(piece, window, cx)
    }

    fn menu_guard(&self, _: gpui::EntityId, _: &str, _: &str, _: bool) -> Option<MenuGuard> {
        panic!("拖动不应打开菜单")
    }

    fn drag_guard(
        &self,
        desktop: gpui::EntityId,
        plugin: &str,
        widget: &str,
        standing: Option<Standing>,
    ) -> Option<DragGuard> {
        assert_eq!(desktop, self.desktop);
        assert_eq!((plugin, widget, standing), ("@a/daily", "sun", Some(Standing::Ready)));
        let source = self.source.clone();
        let before = source.current()?;
        Some(Box::new(move |_, _, _, put| {
            if source.current() == Some(before) {
                put();
            }
        }))
    }

    fn told(&self, deed: DesktopDeed, cx: &mut App) {
        self.heard.told(deed, cx);
    }
}

fn pair(cx: &mut TestAppContext) -> (Bench<'_>, Rc<Source>, Cards) {
    let mut bench = bench(cx);
    let source = Rc::new(Source::default());
    source.installed.set(Some(1));
    let host = Host {
        heard: bench.heard.clone(),
        desktop: bench.desktop.entity_id(),
        source: source.clone(),
    };
    let mut expected = cards(&[("main", frame(16.0, 16.0)), ("side", frame(16.0, 400.0))]);
    city(&mut expected, 0, "Oslo");
    city(&mut expected, 1, "Rome");
    bench.does(|desktop, cx| {
        desktop.host = Rc::new(host);
        desktop.set(on(), expected.clone(), cx);
    });
    (bench, source, expected)
}

fn settled(bench: &mut Bench<'_>, expected: &Cards, changes: &[Cards]) {
    bench.does(Desktop::drop_it);
    bench.does(|desktop, _| {
        assert_eq!(desktop.carried(), None);
        assert_eq!(desktop.cards(), expected);
    });
    assert_eq!(take_changes(bench), changes);
}

#[gpui::test]
fn a_cross_screen_drop_checks_the_press_owner_after_the_screen_read(cx: &mut TestAppContext) {
    let (mut bench, source, mut expected) = pair(cx);
    for after_release in [false, true] {
        let queries = source.queries.get();
        bench.drag("1", Act::Move, (54, 54), (2376, 320));
        bench.cursor.set(Point { x: 2520, y: 420 });
        bench.does(Desktop::carry);
        assert_eq!(bench.at("1"), Some(Pixels::new(2500, 400, 320, 176)));
        assert_eq!(source.queries.get(), queries + 1);
        city(&mut expected, 0, "Paris");
        bench.does(|desktop, cx| {
            desktop.look(cx);
            if !after_release {
                source.installed.set(Some(2));
            }
            desktop.drop_it(cx);
            assert_eq!(desktop.carried(), Some("1"));
            if after_release {
                source.installed.set(Some(3));
            }
            desktop.set(on(), expected.clone(), cx);
        });
        assert_eq!(bench.at("1"), Some(Pixels::new(24, 24, 480, 264)));
        assert_eq!(bench.at("2"), Some(Pixels::new(1936, 400, 320, 176)));
        settled(&mut bench, &expected, &[]);
    }

    bench.drag("1", Act::Move, (54, 54), (2520, 420));
    city(&mut expected, 0, "Lima");
    city(&mut expected, 1, "Tokyo");
    bench.does(|desktop, cx| {
        desktop.look(cx);
        desktop.drop_it(cx);
        desktop.set(on(), expected.clone(), cx);
    });
    expected.items[0].home = Home { id: "side".into(), key: "1920,0:1920x1080".into() };
    expected.items[0].frame = frame(576.0, 400.0);
    assert_eq!(bench.at("1"), Some(Pixels::new(2496, 400, 320, 176)));
    settled(&mut bench, &expected, std::slice::from_ref(&expected));
}

#[gpui::test]
fn a_fresh_resize_supersedes_a_released_move_and_keeps_its_own_owner(cx: &mut TestAppContext) {
    let (mut bench, source, mut expected) = pair(cx);
    let bottom = Act::Resize(Grip { across: None, down: Some(Side::End) });
    bench.drag("1", Act::Move, (54, 54), (2520, 420));
    let cursor = bench.cursor.clone();
    bench.does(|desktop, cx| {
        desktop.look(cx);
        desktop.drop_it(cx);
        source.installed.set(Some(2));
        cursor.set(Point { x: 2000, y: 576 });
        desktop.grab("2", bottom, cx);
        assert_eq!(desktop.seats["1"].at, Some(Pixels::new(24, 24, 480, 264)));
        cursor.set(Point { x: 2000, y: 672 });
        desktop.carry(cx);
    });
    assert_eq!(bench.at("2"), Some(Pixels::new(1936, 400, 320, 272)));
    assert!(take_changes(&bench).is_empty());
    city(&mut expected, 1, "Lima");
    bench.does(|desktop, cx| {
        assert_eq!(desktop.carried(), Some("2"));
        desktop.set(on(), expected.clone(), cx);
        desktop.drop_it(cx);
    });
    expected.items[1].home.key = "1920,0:1920x1080".into();
    expected.items[1].frame = Frame::new(16.0, 400.0, 320.0, 272.0);
    settled(&mut bench, &expected, std::slice::from_ref(&expected));

    bench.drag("2", bottom, (2000, 672), (2000, 720));
    source.installed.set(None);
    settled(&mut bench, &expected, &[]);
    assert_eq!(bench.at("2"), Some(Pixels::new(1936, 400, 320, 272)));
}

#[gpui::test]
fn neither_an_unproven_press_nor_a_removed_copy_can_be_recovered_at_release(cx: &mut TestAppContext) {
    let (mut bench, source, mut expected) = pair(cx);
    source.installed.set(None);
    bench.drag("1", Act::Move, (54, 54), (2520, 420));
    assert_eq!(bench.at("1"), Some(Pixels::new(24, 24, 480, 264)));
    source.installed.set(Some(2));
    settled(&mut bench, &expected, &[]);

    bench.drag("1", Act::Move, (54, 54), (2520, 420));
    expected.remove("1").unwrap();
    bench.does(|desktop, cx| {
        desktop.look(cx);
        desktop.drop_it(cx);
        desktop.set(on(), expected.clone(), cx);
    });
    assert_eq!(bench.at("1"), None);
    assert_eq!(bench.at("2"), Some(Pixels::new(1936, 400, 320, 176)));
    settled(&mut bench, &expected, &[]);
}
