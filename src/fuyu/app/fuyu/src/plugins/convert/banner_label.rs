use super::{hover_text, view};

pub(in crate::plugins) fn text(button: &view::Button) -> String {
    let label = hover_text(&button.label);
    if label.is_empty() { hover_text(&button.name) } else { label }
}

#[cfg(test)]
mod tests {
    use app_shell_core::arbiter::banner::Queue;
    use fuyu_api::raw;

    use super::super::{Arrival, Assets, Banner, notice, unpacked, view};
    use crate::plugins::placed::decode;

    fn converted(plugin: &str, banner: &view::Banner) -> Banner {
        let assets = Assets { svg: &|_| None, picture: &|_| None };
        let arrival = Arrival { by_user: false, at: 0.0 };
        notice(plugin, "draft", banner, None, arrival, assets).banner.cleaned()
    }

    #[test]
    fn rust_and_node_icon_buttons_keep_the_same_answer_and_reading_requirements() {
        let save = view::Button::icon_only("save", "保存草稿")
            .on(7).seals("draft-7").with_delay_ms(100).after_reading()
            .danger().shortcut("Ctrl+S").confirm("确认保存？");
        let later = view::button("Later").on(8).primary().with_delay_ms(850);
        let rust = view::Banner::new().with_title("Draft".into()).with_buttons(vec![save, later]);
        let rust = raw(&rust).unwrap();
        let node = r#"{"title":"Draft","buttons":[
            {"icon":{"name":"save"},"name":"保存草稿","style":"ghost","on":"7",
             "seal":"draft-7","delay_ms":100,"after_reading":true,"tone":"danger",
             "shortcut":"Ctrl+S","confirm":"确认保存？"},
            {"label":"Later","on":"8","style":"primary","delay_ms":850}
        ]}"#;
        for payload in [rust.get(), node] {
            let banner = decode::<view::Banner>(payload.as_bytes()).unwrap();
            let made = converted("@one/editor", &banner);
            let [save, later] = made.buttons.as_slice() else { panic!("expected two buttons") };
            assert_eq!(save.label, "保存草稿");
            assert_eq!(save.confirm, "确认保存？");
            assert_eq!(save.shortcut, "Ctrl+S");
            assert!(made.sealed && save.after_reading && save.danger && !save.primary);
            assert!(!save.disabled && !save.busy && !save.travels());
            assert_eq!(save.delay_ms, 500);
            assert_eq!(unpacked(save.action.clone()), (view::Action::of(&7), "draft-7".to_owned()));
            assert_eq!(later.label, "Later");
            assert!(later.primary && !later.after_reading && !later.danger);
            assert_eq!(later.delay_ms, 850);
            assert_eq!(later.action, "8");
        }
    }

    #[test]
    fn readable_labels_win_and_blank_labels_use_their_own_name() {
        let mixed = view::button(" 保存\nSave ").icon("save").with_name("Save draft".into()).on(1);
        let icon = view::Button::icon_only("copy", " \t复制\0Copy\u{202e} ").on(2).busy(true).disabled(true);
        for blank in ["  \t\n", "\0\u{200b}\u{200d}\u{2066}\u{fe0f}"] {
            let other = icon.clone().with_label(blank.into());
            let banner = view::Banner::new().with_buttons(vec![mixed.clone(), other]);
            let made = converted("@one/editor", &banner);
            assert_eq!(made.buttons[0].label, "保存 Save");
            assert_eq!(made.buttons[1].label, "复制 Copy");
            assert!(made.buttons[1].disabled && made.buttons[1].busy);
        }
    }

    #[test]
    fn identical_short_names_keep_both_actions_in_order_and_separate_owners() {
        let prefix = format!("{}📦", "字".repeat(22));
        let mut queue = Queue::default();
        for (plugin, first, second) in [("@one/editor", 1, 2), ("@two/editor", 3, 4)] {
            let a = view::Button::icon_only("copy", format!("{prefix}到甲")).on(first);
            let b = view::Button::icon_only("copy", format!("{prefix}到乙")).on(second);
            let banner = view::Banner::new().with_buttons(vec![a, b]);
            queue.put(converted(plugin, &banner), &[], 0.0);
        }
        for (plugin, first, second) in [("@one/editor", "1", "2"), ("@two/editor", "3", "4")] {
            let banner = queue.banner(plugin, "draft").unwrap();
            let [a, b] = banner.buttons.as_slice() else { panic!("expected two buttons") };
            assert_eq!(a.label, format!("{prefix}…"));
            assert_eq!(a.label, b.label);
            assert_eq!((a.action.as_str(), b.action.as_str()), (first, second));
        }
    }

    #[test]
    fn renaming_an_icon_keeps_its_action_and_an_unreadable_name_never_exposes_it() {
        let icon = view::Button::icon_only("save", "Save").on("write").seals("record");
        let make = |name: &str| view::Banner::new().with_buttons(vec![icon.clone().with_name(name.into())]);
        let original = converted("@one/editor", &make("Save"));
        let renamed = converted("@one/editor", &make("保存"));
        assert_eq!(renamed.buttons[0].label, "保存");
        assert_eq!(original.buttons[0].action, renamed.buttons[0].action);
        for blank in ["", " \t\n"] {
            let invalid = raw(&make(blank)).unwrap();
            assert!(decode::<view::Banner>(invalid.get().as_bytes()).is_err());
        }
        let invisible = converted("@one/editor", &make("\0\u{200b}\u{2066}"));
        assert!(invisible.buttons[0].label.is_empty());
    }

    #[test]
    fn rust_and_node_use_the_label_then_the_buttons_own_name() {
        let save = view::button(" 存\nCafe\u{301} 👩\u{200d}💻 ").with_name("Save".into()).on(1);
        let later = view::button("\0\u{200b}\u{2066}").with_name(" 稍后\tLater ".into()).on(2);
        let rust = view::Banner::new().with_title("Draft".into()).with_buttons(vec![save, later]);
        let rust = raw(&rust).unwrap();
        let node = r#"{"title":"Draft","buttons":[
            {"label":" 存\nCafe\u0301 👩\u200d💻 ","name":"Save","on":"1"},
            {"label":"\u0000\u200b\u2066","name":" 稍后\tLater ","on":"2"}
        ]}"#;
        for payload in [rust.get(), node] {
            let banner = decode::<view::Banner>(payload.as_bytes()).unwrap();
            let made = converted("@one/editor", &banner);
            let [save, later] = made.buttons.as_slice() else { panic!("expected two buttons") };
            assert_eq!(save.label, "存 Cafe\u{301} 👩\u{200d}💻");
            assert_eq!(later.label, "稍后 Later");
        }
    }

    #[test]
    fn one_unnamed_button_rejects_the_whole_rust_or_node_banner() {
        let ok = view::button("OK").on(1);
        let blank = view::button("\u{200c}\u{200d}\u{fe0f}").on(7);
        let icon = view::Button::icon_only("save", "\0\u{200b}\u{2066}").on(8);
        let approve = icon.clone().with_label(blank.label.clone()).primary()
            .seals("draft-8").shortcut("Ctrl+S").confirm("Save?");
        let cases = [
            (vec![ok.clone().with_name(" ".into())], r#"{"title":"Draft","buttons":[{"label":"OK","name":" ","on":"1"}]}"#),
            (vec![ok.confirm(" ")], r#"{"title":"Draft","buttons":[{"label":"OK","confirm":" ","on":"1"}]}"#),
            (vec![blank], r#"{"title":"Draft","buttons":[{"label":"\u200c\u200d\ufe0f","on":"7"}]}"#),
            (vec![icon], r#"{"title":"Draft","buttons":[
                {"icon":{"name":"save"},"style":"ghost","name":"\u0000\u200b\u2066","on":"8"}
            ]}"#),
            (vec![view::button("Later").on(9), approve], r#"{"title":"Draft","buttons":[
                {"label":"Later","on":"9"},
                {"icon":{"name":"save"},"style":"primary","label":"\u200c\u200d\ufe0f","name":"\u0000\u200b\u2066",
                 "on":"8","seal":"draft-8","shortcut":"Ctrl+S","confirm":"Save?"}
            ]}"#),
        ];
        for (buttons, node) in cases {
            let rust = view::Banner::new().with_title("Draft".into()).with_buttons(buttons);
            let rust = raw(&rust).unwrap();
            for payload in [rust.get(), node] {
                let error = decode::<view::Banner>(payload.as_bytes()).unwrap_err();
                assert_eq!(error, view::Broken::Unnamed("按钮").to_string());
            }
        }
    }
}
