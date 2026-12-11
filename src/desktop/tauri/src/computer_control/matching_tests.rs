use super::{locate, same_element, still_matches};
use crate::computer_control::{guards::RefTarget, Bounds, NativeNode, NativeWindow};

#[derive(Clone, Debug)]
struct Fake {
    role: &'static str,
    name: &'static str,
    bounds: Bounds,
    children: Vec<Fake>,
}

fn at(x: f64, y: f64, width: f64, height: f64) -> Bounds {
    Bounds { x, y, width, height }
}

fn button(name: &'static str, x: f64, y: f64) -> Fake {
    Fake { role: "button", name, bounds: at(x, y, 50.0, 40.0), children: Vec::new() }
}

fn group(children: Vec<Fake>) -> Fake {
    Fake { role: "group", name: "", bounds: Bounds::default(), children }
}

fn window_at(x: f64, y: f64) -> NativeWindow {
    NativeWindow {
        id: 5,
        pid: 50,
        app_name: "Calculator".to_owned(),
        bundle_or_exe: "/System/Applications/Calculator.app".to_owned(),
        title: String::new(),
        bounds: at(x, y, 240.0, 320.0),
        focused: true,
        minimized: false,
    }
}

fn shifted(tree: &Fake, dx: f64, dy: f64) -> Fake {
    let mut moved = tree.clone();
    if moved.bounds.width > 0.0 {
        moved.bounds.x += dx;
        moved.bounds.y += dy;
    }
    moved.children = tree.children.iter().map(|child| shifted(child, dx, dy)).collect();
    moved
}

fn read(node: &Fake, path: Vec<u32>) -> NativeNode {
    NativeNode {
        path,
        role: node.role.to_owned(),
        name: node.name.to_owned(),
        value: None,
        bounds: node.bounds,
        actions: Vec::new(),
        enabled: true,
        focused: false,
        identity: None,
    }
}

fn snapshot_target(root: &Fake, window: &NativeWindow, path: &[u32]) -> RefTarget {
    let node = locate(root.clone(), path, |fake| fake.children.clone()).expect("path exists in the snapshot");
    RefTarget::of(window, &read(&node, path.to_vec()))
}

fn matches_now(target: &RefTarget, root: &Fake, window: &NativeWindow) -> Option<bool> {
    let node = locate(root.clone(), &target.path, |fake| fake.children.clone())?;
    Some(still_matches(target, window, &read(&node, target.path.clone())))
}

fn keypad(with_clear: bool) -> Fake {
    let mut row = Vec::new();
    if with_clear {
        row.push(button("AC", 0.0, 100.0));
    }
    row.extend([button("7", 50.0, 100.0), button("8", 100.0, 100.0), button("9", 150.0, 100.0)]);
    group(vec![group(row)])
}

#[test]
fn an_unchanged_tree_still_matches_even_after_the_window_moves() {
    let window = window_at(0.0, 0.0);
    let tree = keypad(true);
    let seven = snapshot_target(&tree, &window, &[0, 1]);
    assert_eq!(seven.name, "7");
    assert_eq!(matches_now(&seven, &tree, &window), Some(true));
    assert_eq!(matches_now(&seven, &shifted(&tree, 300.0, 120.0), &window_at(300.0, 120.0)), Some(true));
    assert_eq!(matches_now(&seven, &shifted(&tree, 3.0, -4.0), &window), Some(true));
    assert_eq!(matches_now(&seven, &shifted(&tree, 0.0, 12.0), &window), Some(false));
}

#[test]
fn a_removed_sibling_shifts_the_path_onto_the_next_button_and_is_refused() {
    let window = window_at(0.0, 0.0);
    let seven = snapshot_target(&keypad(true), &window, &[0, 1]);
    let after = keypad(false);
    let landed = locate(after.clone(), &seven.path, |fake| fake.children.clone()).expect("path still exists");
    assert_eq!((landed.role, landed.name), ("button", "8"));
    assert_eq!(matches_now(&seven, &after, &window), Some(false));
}

#[test]
fn an_added_sibling_with_the_same_role_and_name_is_refused_by_position() {
    let window = window_at(0.0, 0.0);
    let item = |top: f64| Fake { role: "listItem", name: "", bounds: at(0.0, top, 240.0, 40.0), children: vec![button("Delete", 180.0, top)] };
    let before = group((0..3).map(|index| item(40.0 * f64::from(index))).collect());
    let target = snapshot_target(&before, &window, &[1, 0]);
    assert_eq!(target.name, "Delete");
    let banner = Fake { role: "listItem", name: "", bounds: at(0.0, 0.0, 240.0, 24.0), children: vec![button("Delete", 180.0, 0.0)] };
    let after = group(std::iter::once(banner).chain(before.children.iter().map(|row| shifted(row, 0.0, 24.0))).collect());
    let landed = locate(after.clone(), &target.path, |fake| fake.children.clone()).expect("path still exists");
    assert_eq!((landed.role, landed.name, landed.bounds.y), ("button", "Delete", 24.0));
    assert_eq!(matches_now(&target, &after, &window), Some(false));
}

#[test]
fn a_whole_row_shift_needs_the_element_identity_to_be_refused() {
    let window = window_at(0.0, 0.0);
    let item = |top: f64| Fake { role: "listItem", name: "", bounds: at(0.0, top, 240.0, 40.0), children: vec![button("Delete", 180.0, top)] };
    let before = group((0..3).map(|index| item(40.0 * f64::from(index))).collect());
    let target = snapshot_target(&before, &window, &[1, 0]);
    let after = group(std::iter::once(item(0.0)).chain(before.children.iter().map(|row| shifted(row, 0.0, 40.0))).collect());
    assert_eq!(matches_now(&target, &after, &window), Some(true));
    assert!(!same_element(Some(&"row-1"), Some(&"row-0")));
    assert!(!same_element(Some(&"row-1"), None::<&&str>));
    assert!(same_element(Some(&"row-1"), Some(&"row-1")));
    assert!(same_element(None::<&&str>, Some(&"row-0")));
}

#[test]
fn role_change_or_missing_bounds_are_handled() {
    let window = window_at(0.0, 0.0);
    let tree = keypad(true);
    let seven = snapshot_target(&tree, &window, &[0, 1]);
    let mut as_text = tree.clone();
    as_text.children[0].children[1].role = "text";
    assert_eq!(matches_now(&seven, &as_text, &window), Some(false));
    let mut hidden = tree.clone();
    hidden.children[0].children[1].bounds = Bounds::default();
    assert_eq!(matches_now(&seven, &hidden, &window), Some(false));
    let mut unplaced = tree.clone();
    unplaced.children[0].children[1].bounds = Bounds::default();
    let no_bounds = snapshot_target(&unplaced, &window, &[0, 1]);
    assert_eq!(matches_now(&no_bounds, &tree, &window), Some(true));
    assert_eq!(matches_now(&seven, &group(Vec::new()), &window), None);
}
