use fuyu_libs_edits::block::{cut, put};

const BEGIN: &str = "# BEGIN fuyu";
const END: &str = "# END fuyu";

#[test]
fn a_block_is_put_at_the_end_and_taken_out_again() {
    for before in ["", "a = 1\n", "a = 1\r\nb = 2\r\n", "a = 1\n\n[b]\n"] {
        let with = put(before, BEGIN, END, "x = 1\ny = 2\n").unwrap();
        assert!(with.contains("x = 1") && with.starts_with(before));
        assert_eq!(cut(&with, BEGIN, END).unwrap(), before);
    }
    let open = put("a = 1", BEGIN, END, "x").unwrap();
    assert_eq!(cut(&open, BEGIN, END).unwrap().trim_end(), "a = 1");
}

#[test]
fn a_byte_order_mark_stays_first_and_hides_no_marker() {
    for text in ["\u{feff}", "\u{feff}[a]\nx = 1\n"] {
        let written = put(text, "# BEGIN x", "# END x", "y = 2").unwrap();
        assert!(written.starts_with('\u{feff}') && written.matches('\u{feff}').count() == 1, "{written:?}");
        assert_eq!(cut(&written, "# BEGIN x", "# END x").unwrap(), text);
    }
    assert_eq!(cut("\u{feff}# BEGIN x\ny\n# END x\n", "# BEGIN x", "# END x").unwrap(), "\u{feff}");
}

#[test]
fn a_block_is_replaced_where_it_is() {
    let text = "a\n# BEGIN fuyu\nold\n# END fuyu\nb\n";
    let new = put(text, BEGIN, END, "new").unwrap();
    assert_eq!(new, "a\n# BEGIN fuyu\nnew\n# END fuyu\nb\n");
    assert_eq!(cut(&new, BEGIN, END).unwrap(), "a\nb\n");
}

#[test]
fn half_a_block_is_left_alone() {
    for text in [
        "# BEGIN fuyu\nx\n",
        "x\n# END fuyu\n",
        "# BEGIN fuyu\n# BEGIN fuyu\n# END fuyu\n",
    ] {
        assert!(cut(text, BEGIN, END).is_err() && put(text, BEGIN, END, "y").is_err());
    }
    assert_eq!(cut("nothing\n", BEGIN, END).unwrap(), "nothing\n");
}
