use super::blocks;

fn sound(text: &str) -> bool {
    blocks(text).expect("a list").iter().all(|block| block.sound)
}

#[test]
fn what_fuyu_and_the_plugin_host_write_is_sound() {
    for text in [
        "- id: timer\n  disabled: true\n",
        "- id: \"@fuyu/pomodoro\"\n  source: market\n  official: true\n\n# mine\n- id: timer\n  config:\n    sound: false\n    shortcut: \"Ctrl+Alt+J\"\n",
        "- id: app-notices\n  config:\n    apps: \"[{\\\"id\\\":\\\"a: b\\\"}]\"\n  disabled: true # off for now\n",
        "- id: dev\n  source: dev\n  path: C:\\plugins\\mine\n  replaces:\n    - ai/v1\n    - id: x\n      url: https://example.com/a?b=c\n",
        "- id: a\n  config: {}\n- id: b\n  list: [1, \"]\", {a: 2}] # two\n- id: c\n  long: [1,\n    2]\n",
        "- id: a\n  text: |\n    anything: [goes\n      here\n  disabled: false\n",
    ] {
        assert!(sound(text), "{text}");
    }
}

#[test]
fn damage_is_noticed() {
    for text in [
        "- id: [broken\n   : : {{{\n\tx",
        "- id: a\n  config: [unclosed\n",
        "- id: \"clipboard\n  disabled: true\n",
        "- id: a\n\tdisabled: true\n",
        "- id: a\n  disabled: true: false\n",
        "- id: a\n  disabled: true\n  disabled: false\n",
        "- id: a\n disabled: true\n",
        "- id: a\n    disabled: true\n",
        "- id: a\n  config:\n      one: 1\n    two: 2\n",
        "- id: a\n  config: {a: 1]\n",
        "- id: a\nclip\n",
        "- 123\n",
        "-\n",
    ] {
        assert!(!sound(text), "{text}");
    }
    assert!(blocks("plugins:\n  - id: a\n").is_none());
    assert!(blocks("[{ id: a }]").is_none());
}

#[test]
fn a_broken_entry_still_tells_its_name_and_switch() {
    let found = blocks("- id: 'music'\n  config: [unclosed\n  disabled: true # off\n- id: [x\n").unwrap();
    assert_eq!((found[0].id.as_deref(), found[0].disabled.as_deref(), found[0].sound), (Some("music"), Some("true"), false));
    assert_eq!((found[1].id.as_deref(), found[1].disabled.as_deref(), found[1].sound), (None, None, false));
}
