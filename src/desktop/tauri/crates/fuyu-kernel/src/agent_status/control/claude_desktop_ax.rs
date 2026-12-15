use std::collections::VecDeque;

use fuyu_platform::macos::{
    accessibility::{self, Element},
    apps,
};

use super::claude_desktop::{ComposerView, BUNDLE_ID};

const AX_TIMEOUT_SECONDS: f32 = 0.5;
const MAX_PARENTS: usize = 80;
const SEARCH_LIMIT: usize = 4000;
const SEARCH_DEPTH: usize = 40;

pub fn claude_pid() -> Option<i32> {
    apps::pid_for_bundle_id(BUNDLE_ID)
}

pub fn trusted() -> bool {
    accessibility::is_trusted()
}

pub fn bring_to_front(pid: i32) -> bool {
    apps::activate_main_window(pid)
}

fn application(pid: i32) -> Option<Element> {
    let app = Element::application_with_timeout(pid, AX_TIMEOUT_SECONDS)?;
    let _ = app.set_boolean("AXManualAccessibility", true);
    Some(app)
}

pub fn read_view(pid: i32) -> ComposerView {
    let front = apps::frontmost_pid() == Some(pid);
    let Some(focused) = application(pid).and_then(|app| app.element("AXFocusedUIElement")) else {
        return ComposerView { front, ..ComposerView::default() };
    };
    ComposerView {
        front,
        web_title: web_title_of(&focused),
        role: focused.text("AXRole"),
        classes: focused.strings("AXDOMClassList"),
        value: focused.text("AXValue"),
    }
}

fn web_title_of(element: &Element) -> Option<String> {
    let mut current = element.parent();
    for _ in 0..MAX_PARENTS {
        let node = current?;
        if node.text("AXRole").as_deref() == Some("AXWebArea") {
            return node.text("AXTitle");
        }
        current = node.parent();
    }
    None
}

fn is_composer(element: &Element) -> bool {
    ComposerView {
        role: element.text("AXRole"),
        classes: element.strings("AXDOMClassList"),
        ..ComposerView::default()
    }
    .is_composer()
}

pub fn focus_composer(pid: i32) -> bool {
    let Some(window) = application(pid).and_then(|app| app.element("AXMainWindow").or_else(|| app.element("AXFocusedWindow"))) else {
        return false;
    };
    let mut found = Vec::new();
    let mut queue = VecDeque::from([(window, 0usize)]);
    let mut budget = SEARCH_LIMIT;
    while let Some((node, depth)) = queue.pop_front() {
        if budget == 0 || found.len() > 1 {
            break;
        }
        budget -= 1;
        if is_composer(&node) {
            found.push(node);
            continue;
        }
        if depth < SEARCH_DEPTH {
            queue.extend(node.children().into_iter().map(|child| (child, depth + 1)));
        }
    }
    match found.as_slice() {
        [only] => only.set_boolean("AXFocused", true),
        _ => false,
    }
}
