use gpui::{ParentElement, TestAppContext};

use super::*;
use crate::testing::{Seen, show};

#[test]
fn every_file_type_has_an_icon_that_is_there() {
    for ending in ["png", ".MP4", "flac", "zip", "csv", "pptx", "rs", "toml", "md", "exe", "", "strange"] {
        assert!(has_icon(file_icon(ending)), "{ending}");
    }
    assert!(has_icon(UNKNOWN) && has_icon("loader-circle"));
    assert_eq!(file_icon(".PNG"), "file-image");
}

#[gpui::test]
fn only_a_named_icon_is_read_out(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div().child(Icon::new("timer").name("计时")).child(Icon::new("not-an-icon")));
    let pictures: Vec<_> = cx.nodes().into_iter().filter(|node| node.role() == Role::Image).collect();
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].label(), Some("计时"));
}
