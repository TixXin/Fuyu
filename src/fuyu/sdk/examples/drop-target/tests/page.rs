use drop_target::Dock;
use fuyu_plugin::api::{Inbound, Json, Outbound, Start, decode, read_batch};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Frame, Node, Point, Runtime, Surface};

#[test]
fn drops_keep_their_paths_and_report_only_the_target_and_count() {
    let mut runtime = Runtime::<Dock>::default();
    let start = Start::new(1).with_locale("zh-CN".into());
    let _ = runtime.turn(vec![Ok(Inbound::Start(Box::new(start)))]);
    let drops = read_batch::<Inbound>(include_bytes!("drops.json"));
    let running = "正在运行 · 编辑器 · 3 个文件";
    let one = || Json::from(vec!["/tmp/a.txt"]);
    let expected = [
        (Some("dock"), Some("editor"), Json::from(vec!["C:/z.txt", "C:/甲 图.png", "C:/z.txt"]), "固定 · 编辑器 · 3 个文件"),
        (Some("dock"), Some("photos"), Json::from(vec!["/tmp/z.txt", "/tmp/甲 图.png", "/tmp/z.txt"]), "固定 · 相册 · 3 个文件"),
        (Some("dock"), None, Json::from(vec!["/tmp/z.txt"]), "固定 · 无目标 · 1 个文件"),
        (Some("running"), Some("editor"), Json::from(vec![r"D:\z.txt", r"D:\a.txt", r"D:\z.txt"]), running),
        (Some("missing"), Some("editor"), one(), running),
        (None, Some("editor"), one(), running),
        (Some("running"), Some(""), one(), running),
        (Some("running"), Some("photos"), one(), running),
        (Some("dock"), Some("editor"), Json::Array(vec![Json::from("/tmp/a.txt"), Json::Bool(false)]), running),
        (Some("running"), None, one(), "正在运行 · 无目标 · 1 个文件"),
    ];
    assert_eq!(drops.len(), expected.len());
    for (message, (list, row, value, label)) in drops.into_iter().zip(expected) {
        let Ok(Inbound::Act { act, surface, .. }) = &message else { panic!("expected an action") };
        assert_eq!(act.list.as_deref(), list);
        assert_eq!(act.row.as_deref(), row);
        assert_eq!(act.value, Some(value));
        let render = Inbound::Render { id: 12, surface: surface.clone(), frame: Frame::new(560, 200, false) };
        let replies = runtime.turn(vec![message, Ok(render)]);
        let tree = replies.iter().find_map(|reply| match reply {
            Outbound::Done { id: 12, body } => Some(decode::<Node>(body.get().as_bytes()).unwrap()),
            _ => None,
        });
        let Some(Node::Stack(stack)) = tree else { panic!("expected the dock") };
        let [Node::Stack(pair), Node::Text(status)] = stack.children.as_slice() else { panic!("expected grids and status") };
        let grids = [("dock", &["editor", "photos"][..]), ("running", &["editor"][..])];
        assert_eq!(pair.children.len(), grids.len());
        for (group, (id, rows)) in pair.children.iter().zip(grids) {
            let Node::Stack(group) = group else { panic!("expected a group") };
            let [Node::List(grid)] = group.children.as_slice() else { panic!("expected a grid") };
            assert!(grid.takes && grid.cells.is_some());
            assert_eq!(grid.id, id);
            assert_eq!(grid.rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), rows);
            assert_eq!(grid.on_files.read::<String>().as_deref(), Some("dock-files"));
        }
        assert_eq!(status.spans[0].text, label);
    }
}

#[test]
fn the_same_editor_can_receive_files_in_either_grid() {
    let mut host = Fake::<Dock>::new().start();
    let bar = Surface::new(Point::Window, "bar");
    let paths = &["/tmp/z.txt", "/tmp/a.txt"];
    host.drop_files_on(&bar, "dock", "editor", paths);
    assert!(host.texts(&bar).iter().any(|s| s == "固定 · 编辑器 · 2 个文件"));
    host.drop_files_on(&bar, "running", "editor", paths);
    assert!(host.texts(&bar).iter().any(|s| s == "正在运行 · 编辑器 · 2 个文件"));
    host.drop_files(&bar, "running", paths);
    assert!(host.texts(&bar).iter().any(|s| s == "正在运行 · 无目标 · 2 个文件"));
}
