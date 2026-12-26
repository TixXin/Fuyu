use drop_target::Dock;
use fuyu_plugin::api::{Inbound, Json, Outbound, Start, decode, read_batch};
use fuyu_plugin::{Frame, Node, Point, Runtime, Surface};

#[test]
fn drops_keep_their_paths_and_report_only_the_target_and_count() {
    let mut runtime = Runtime::<Dock>::default();
    let start = Start::new(1).with_locale("zh-CN".into());
    let _ = runtime.turn(vec![Ok(Inbound::Start(Box::new(start)))]);
    let drops = read_batch::<Inbound>(include_bytes!("drops.json"));
    let expected = [
        (Some("editor"), vec!["C:/z.txt", "C:/甲 图.png", "C:/z.txt"], "编辑器 · 3 个文件"),
        (Some("photos"), vec!["/tmp/z.txt", "/tmp/甲 图.png", "/tmp/z.txt"], "相册 · 3 个文件"),
        (None, vec!["/tmp/z.txt"], "无目标 · 1 个文件"),
    ];
    assert_eq!(drops.len(), expected.len());
    for (message, (row, paths, label)) in drops.into_iter().zip(expected) {
        let Ok(Inbound::Act { act, .. }) = &message else { panic!("expected a drop") };
        assert_eq!(act.list.as_deref(), Some("dock"));
        assert_eq!(act.row.as_deref(), row);
        assert_eq!(act.value, Some(Json::from(paths)));
        let surface = Surface::new(Point::Window, "bar");
        let render = Inbound::Render { id: 5, surface, frame: Frame::new(360, 160, false) };
        let replies = runtime.turn(vec![message, Ok(render)]);
        let tree = replies.iter().find_map(|reply| match reply {
            Outbound::Done { id: 5, body } => Some(decode::<Node>(body.get().as_bytes()).unwrap()),
            _ => None,
        });
        let Some(Node::Stack(stack)) = tree else { panic!("expected the dock") };
        let [Node::List(dock), Node::Text(status)] = stack.children.as_slice() else { panic!("expected the grid and status") };
        assert!(dock.takes);
        assert_eq!(dock.id, "dock");
        assert_eq!(dock.rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["editor", "photos"]);
        assert_eq!(dock.on_files.read::<String>().as_deref(), Some("dock-files"));
        assert_eq!(status.spans[0].text, label);
    }
}
