use std::sync::Arc;

use fuyu_plugin::fake::Fake;
use fuyu_system_integration::dialog::FakeDialog;

use super::*;

#[test]
fn each_click_consumes_one_answer() {
    let dialog = Arc::new(FakeDialog::for_clicks());
    dialog.push(Ok(Some(vec!["C:/照片/甲 图.png".into(), "//nas/共享/乙 图.png".into()])));
    dialog.push(Ok(Some(vec!["/Users/me/归档 目录".into()])));
    dialog.push(Ok(Some(vec!["/Users/me/报告 1.txt".into()])));
    dialog.push(Ok(None));
    dialog.push(Err(Failure::new("busy", "busy")));
    dialog.push(Err(Failure::new("failed", "failed")));
    let mut host = Fake::<Sample>::new().serve::<DialogV1>(dialog).start();
    let page = Surface::page("main");
    for (button, status) in [
        ("选文件", "已选 2 项"),
        ("选目录", "已选 1 项"),
        ("选保存位置", "已选 1 项"),
        ("选文件", "已取消"),
        ("选目录", "请先关掉上一个选择框"),
        ("选文件", "无法选择路径"),
    ] {
        host.click(&page, button);
        assert!(host.texts(&page).iter().any(|text| text == status));
    }
}
