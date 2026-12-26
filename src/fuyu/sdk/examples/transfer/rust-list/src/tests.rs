use std::sync::Arc;

use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{Contents, FakeFs};

use super::*;

const SAMPLE: &[u8] = include_bytes!("../../sample.json");
const RETURN: &[u8] = include_bytes!("../../return.json");

#[test]
fn cancellation_and_confirmation_are_separate_from_reading() {
    let page = Surface::page("main");
    for (system, picked, folder, path) in [
        ("windows", r"C:\共享 空间\清单.json", r"C:\共享 空间", "C:/共享 空间"),
        ("macos", "/共享 空间/清单.json", "/共享 空间/", "/共享 空间"),
    ] {
        let fs = Arc::new(FakeFs::default());
        let open = || Fake::<List>::new().system(system).at(42).serve::<FsV1>(fs.clone()).start();
        let input = format!("{path}/清单.json");
        let output = format!("{path}/todos-42.json");
        let mut app = open();
        app.fill(&page, "file", "");
        fs.put(&input, include_bytes!("../../bad-version.json").to_vec());
        app.fill(&page, "file", picked);
        assert!(app.texts(&page).iter().any(|s| s.contains("数据版本不匹配")));
        fs.put(&input, vec![b' '; transfer::MAX_BYTES + 1]);
        app.fill(&page, "file", picked);
        assert!(app.texts(&page).iter().any(|s| s.contains("超过 256 KiB")));
        fs.put(&input, RETURN);
        app.fill(&page, "file", picked);
        app.click(&page, "取消");
        assert!(open().plugin().items.is_empty());
        app.fill(&page, "file", picked);
        assert!(app.plugin().items.is_empty());
        fs.put(&input, SAMPLE);
        app.click(&page, "确认导入");
        assert_eq!(app.plugin().items.len(), 3);
        assert_eq!(fs.file(&input).unwrap(), SAMPLE);
        let mut reopened = open();
        assert_eq!(reopened.plugin().items.len(), 3);
        reopened.fill(&page, "folder", folder);
        let bytes = fs.file(&output).unwrap();
        let file = transfer::decode(&bytes, &[SCHEMA]).unwrap();
        assert_eq!(file.source, SOURCE);
        assert_eq!(file.records[0].key, "9007199254740993");
        assert_eq!(file.records.len(), 3);
        fs.put(&output, SAMPLE);
        reopened.fill(&page, "folder", folder);
        assert_eq!(fs.file(&output).unwrap(), SAMPLE);
        assert!(!reopened.texts(&page).iter().any(|s| s.starts_with("已导出")));
    }
}

#[test]
fn failed_save_leaves_the_old_list_and_requires_a_reload() {
    let page = Surface::page("main");
    let mut app = Fake::<List>::new().start();
    let reply = |bytes: &[u8]| Contents::new(Content::Bytes(Bytes::new(bytes.to_vec())), bytes.len() as u64);
    app.reply(app.calls()[0].id, &reply(SAMPLE));
    app.fill(&page, "file", "/交接.json");
    app.reply(app.calls()[0].id, &reply(RETURN));
    assert!(app.calls().is_empty());
    app.click(&page, "确认导入");
    assert_eq!(app.calls().len(), 1);
    assert_eq!(app.calls()[0].method, "write");
    app.fail(app.calls()[0].id, "failed", "write failed");
    assert_eq!(app.plugin().items.len(), 2);
    assert!(app.texts(&page).iter().any(|s| s == "重新读取"));
    app.click(&page, "重新读取");
    app.reply(app.calls()[0].id, &reply(SAMPLE));
    assert!(app.texts(&page).iter().any(|s| s == "本地共 2 条"));
}
