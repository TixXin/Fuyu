use std::panic::{AssertUnwindSafe, catch_unwind};

use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, Columns, Control, Field, List, Section, column, form, list, row_item};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Row, RowsRequest, Surface};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Default, Serialize, Deserialize)]
struct Probe {
    seen: Vec<Value>,
}

impl Plugin for Probe {
    type Act = String;

    fn view(&self, surface: &Surface, _: &Env) -> Node {
        let mut apps = vec![row_item("editor", "编辑器")];
        if surface.instance.as_deref() == Some("desktop/1") {
            apps.push(row_item("photos", "相册"));
        }
        let field = Field::new("editor", "编辑器", Control::list(Vec::new(), 10, String::new()));
        column([
            Node::from(List::of("pinned", apps).takes("files")),
            List::of("running", [row_item("editor", "编辑器")]).grid(Columns::Count(2)).takes("files").into(),
            list("paged", 1).takes("files").into(),
            list("empty", 0).takes("files").into(),
            List::of("off", [row_item("editor", "编辑器")]).with_on_files(Action::of(&"files")).into(),
            List::of("silent", [row_item("editor", "编辑器")]).takes("files").with_on_files(Action::default()).into(),
            List::of("unnamed", [row_item("", "没有行号")]).takes("files").into(),
            form([Section::new(vec![field])]).on("form").into(),
        ])
        .into()
    }

    fn rows(&self, _: RowsRequest<'_>) -> Vec<Row> {
        vec![row_item("later", "分页行")]
    }

    fn act(&mut self, action: String, cx: &mut Cx<String>) {
        self.seen.push(json!([action, cx.surface(), cx.list(), cx.row(), cx.value::<Vec<String>>()]));
        if action == "form" {
            cx.post("posted".into());
        }
    }
}

fn card(instance: &str) -> Surface {
    Surface::new(Point::Widget, "apps").with_instance(Some(instance.to_owned()))
}

#[test]
fn drops_keep_the_instance_list_row_and_original_paths_separate_from_form_keys() {
    let mut host = Fake::<Probe>::new().start();
    let a = card("desktop/1");
    let b = card("desktop/2");
    let windows = [r"D:\z.txt", r"D:\甲 图.png", r"D:\a.txt", r"D:\z.txt"];
    let mac = ["/tmp/z.txt", "/tmp/a.txt", "/tmp/z.txt"];
    host.drop_files_on(&a, "pinned", "editor", &windows);
    host.drop_files(&a, "pinned", &windows);
    host.drop_files_on(&a, "running", "editor", &mac);
    host.drop_files_on(&b, "running", "editor", &windows);
    host.drop_files(&b, "running", &mac);
    host.drop_files(&a, "empty", &windows);
    host.fill(&a, "editor", json!(mac));
    assert_eq!(host.plugin().seen, [
        json!(["files", a, "pinned", "editor", windows]),
        json!(["files", a, "pinned", null, windows]),
        json!(["files", a, "running", "editor", mac]),
        json!(["files", b, "running", "editor", windows]),
        json!(["files", b, "running", null, mac]),
        json!(["files", a, "empty", null, windows]),
        json!(["form", a, null, "editor", mac]),
        json!(["posted", null, null, null, null]),
    ]);
}

#[test]
fn a_bad_target_never_dispatches_or_searches_another_list_instance_or_page() {
    let mut host = Fake::<Probe>::new().start();
    let a = card("desktop/1");
    let b = card("desktop/2");
    let paths = &["/tmp/z.txt"];
    host.drop_files_on(&a, "pinned", "photos", paths);
    assert_eq!(host.rows(&a, "paged", 0, 1)[0].id, "later");
    for (surface, list, row) in [
        (&a, "missing", "editor"),
        (&a, "running", "photos"),
        (&b, "pinned", "photos"),
        (&a, "paged", "later"),
        (&a, "empty", "editor"),
        (&a, "unnamed", ""),
    ] {
        let result = catch_unwind(AssertUnwindSafe(|| host.drop_files_on(surface, list, row, paths)));
        assert!(result.is_err(), "{surface:?} {list} {row}");
    }
    for list in ["off", "silent"] {
        let row = catch_unwind(AssertUnwindSafe(|| host.drop_files_on(&a, list, "editor", paths)));
        let blank = catch_unwind(AssertUnwindSafe(|| host.drop_files(&a, list, paths)));
        assert!(row.is_err(), "{list} 接收了拖到行上的文件");
        assert!(blank.is_err(), "{list} 接收了拖到空白处的文件");
    }
    assert_eq!(host.plugin().seen, [json!(["files", a, "pinned", "photos", paths])]);
}
