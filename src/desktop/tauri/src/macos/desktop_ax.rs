use std::{
    collections::HashSet,
    ptr::NonNull,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGSize};
use objc2_core_graphics::{
    kCGWindowBounds, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
    CGWindowListCopyWindowInfo, CGWindowListOption,
};

use crate::computer_control::{
    guards::RefTarget,
    is_interactive_role, is_text_role,
    matching::{locate, still_matches},
    next_depth, Bounds, MAX_RAW_DEPTH, NativeAction, NativeError, NativeNode, NativeWindow, SnapshotLimits,
};

use super::{accessibility, apps, fullscreen::{bounds, number}, screen_capture};

const MESSAGING_TIMEOUT_SECONDS: f32 = 0.25;
const ELECTRON_WARMUP: Duration = Duration::from_millis(120);
const ELECTRON_WARMUP_TRIES: usize = 8;
const SPARSE_TREE: usize = 4;
const AX_VALUE_POINT: u32 = 1;
const AX_VALUE_SIZE: u32 = 2;
const AX_ERROR_ATTRIBUTE_UNSUPPORTED: i32 = -25205;
const AX_ERROR_ACTION_UNSUPPORTED: i32 = -25206;
const AX_ERROR_INVALID_ELEMENT: i32 = -25202;

const FIELDS: [&str; 10] = [
    "AXRole",
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXValue",
    "AXEnabled",
    "AXFocused",
    "AXPosition",
    "AXSize",
    "AXChildren",
];
const CHILDREN: &str = "AXChildren";

static AWAKENED: Mutex<Option<HashSet<i32>>> = Mutex::new(None);

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: *const CFType, attribute: *const CFString, value: *mut *mut CFType) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(element: *const CFType, attributes: *const CFArray, options: u32, values: *mut *mut CFArray) -> i32;
    fn AXUIElementSetAttributeValue(element: *const CFType, attribute: *const CFString, value: *const CFType) -> i32;
    fn AXUIElementPerformAction(element: *const CFType, action: *const CFString) -> i32;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: *const CFType, kind: u32, out: *mut core::ffi::c_void) -> u8;
    fn CFGetTypeID(cf: *const CFType) -> usize;
    fn _AXUIElementGetWindow(element: *const CFType, window: *mut u32) -> i32;
}

fn text_of(info: &CFDictionary<CFString, CFType>, key: &CFString) -> String {
    info.get(key)
        .and_then(|value| value.downcast_ref::<CFString>().map(|text| text.to_string()))
        .unwrap_or_default()
}

fn to_bounds(area: super::fullscreen::Area) -> Bounds {
    Bounds { x: area.x, y: area.y, width: area.width, height: area.height }
}

pub(crate) fn list_windows() -> Vec<NativeWindow> {
    let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, 0) else {
        return Vec::new();
    };
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(list) };
    let (layer_key, pid_key, bounds_key, number_key, owner_key, name_key) =
        unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowBounds, kCGWindowNumber, kCGWindowOwnerName, kCGWindowName) };
    let front = apps::frontmost_pid();
    let mut seen_front = false;
    list.iter()
        .filter(|info| number(info, layer_key) == Some(0))
        .filter_map(|info| {
            let pid = i32::try_from(number(&info, pid_key)?).ok()?;
            let area = bounds(&info, bounds_key)?;
            if area.width < 8.0 || area.height < 8.0 {
                return None;
            }
            let focused = !seen_front && front == Some(pid);
            seen_front |= focused;
            Some(NativeWindow {
                id: u64::try_from(number(&info, number_key)?).ok()?,
                pid: u32::try_from(pid).ok()?,
                app_name: text_of(&info, owner_key),
                bundle_or_exe: apps::path(pid).unwrap_or_default(),
                title: text_of(&info, name_key),
                bounds: to_bounds(area),
                focused,
                minimized: false,
            })
        })
        .collect()
}

pub(crate) fn window(id: u64) -> Option<NativeWindow> {
    list_windows().into_iter().find(|window| window.id == id)
}

struct Node(CFRetained<CFType>);

#[derive(Clone)]
pub(crate) struct ElementId(CFRetained<CFType>);

unsafe impl Send for ElementId {}
unsafe impl Sync for ElementId {}

impl PartialEq for ElementId {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

impl std::fmt::Debug for ElementId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ElementId")
    }
}

impl Node {
    fn application(pid: i32) -> Option<Self> {
        let element = unsafe { CFRetained::from_raw(NonNull::new(AXUIElementCreateApplication(pid))?) };
        unsafe { AXUIElementSetMessagingTimeout(&*element, MESSAGING_TIMEOUT_SECONDS) };
        Some(Self(element))
    }

    fn copy(&self, name: &str) -> Result<CFRetained<CFType>, i32> {
        let name = CFString::from_str(name);
        let mut value: *mut CFType = std::ptr::null_mut();
        let status = unsafe { AXUIElementCopyAttributeValue(&*self.0, &*name, &mut value) };
        if status != 0 {
            return Err(status);
        }
        NonNull::new(value).map(|value| unsafe { CFRetained::from_raw(value) }).ok_or(AX_ERROR_ATTRIBUTE_UNSUPPORTED)
    }

    fn children(&self) -> Vec<Node> {
        self.copy(CHILDREN).map(|value| nodes_in(&value)).unwrap_or_default()
    }

    fn window_number(&self) -> Option<u32> {
        let mut number = 0u32;
        let status = unsafe { _AXUIElementGetWindow(&*self.0, &mut number) };
        (status == 0 && number != 0).then_some(number)
    }

    fn fields(&self, names: &CFArray) -> Option<CFRetained<CFArray<CFType>>> {
        let mut values: *mut CFArray = std::ptr::null_mut();
        let status = unsafe { AXUIElementCopyMultipleAttributeValues(&*self.0, names, 0, &mut values) };
        if status != 0 {
            return None;
        }
        let values = unsafe { CFRetained::from_raw(NonNull::new(values)?) };
        Some(unsafe { CFRetained::cast_unchecked(values) })
    }

    fn set(&self, name: &str, value: &CFType) -> i32 {
        let name = CFString::from_str(name);
        unsafe { AXUIElementSetAttributeValue(&*self.0, &*name, value) }
    }

    fn perform(&self, action: &str) -> i32 {
        let action = CFString::from_str(action);
        unsafe { AXUIElementPerformAction(&*self.0, &*action) }
    }
}

fn nodes_in(value: &CFType) -> Vec<Node> {
    let Some(array) = value.downcast_ref::<CFArray>() else {
        return Vec::new();
    };
    let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
    array.iter().map(Node).collect()
}

fn is_ax_value(value: &CFType) -> bool {
    unsafe { CFGetTypeID(value) == AXValueGetTypeID() }
}

fn ax_value<T: Default>(value: &CFType, kind: u32) -> Option<T> {
    if !is_ax_value(value) {
        return None;
    }
    let mut out = T::default();
    let read = unsafe { AXValueGetValue(value, kind, (&mut out as *mut T).cast()) };
    (read != 0).then_some(out)
}

fn as_text(value: Option<&CFType>) -> Option<String> {
    value?.downcast_ref::<CFString>().map(|text| text.to_string())
}

fn as_flag(value: Option<&CFType>) -> Option<bool> {
    value?.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)
}

pub(crate) fn role_name(role: &str, subrole: &str) -> String {
    match (role, subrole) {
        ("AXCheckBox", "AXSwitch") => "switch".to_owned(),
        ("AXRadioButton", "AXTabButton") => "tab".to_owned(),
        ("AXButton", _) => "button".to_owned(),
        ("AXCheckBox", _) => "checkbox".to_owned(),
        ("AXRadioButton", _) => "radio".to_owned(),
        ("AXLink", _) => "link".to_owned(),
        ("AXTextField", _) | ("AXSearchField", _) => "textField".to_owned(),
        ("AXTextArea", _) => "textArea".to_owned(),
        ("AXComboBox", _) => "comboBox".to_owned(),
        ("AXMenuItem", _) | ("AXMenuBarItem", _) => "menuItem".to_owned(),
        ("AXMenuButton", _) | ("AXPopUpButton", _) => "menuButton".to_owned(),
        ("AXSlider", _) | ("AXIncrementor", _) => "slider".to_owned(),
        ("AXRow", "AXOutlineRow") => "treeItem".to_owned(),
        ("AXRow", _) | ("AXCell", _) => "listItem".to_owned(),
        ("AXStaticText", _) => "text".to_owned(),
        ("AXHeading", _) => "heading".to_owned(),
        ("AXWebArea", _) => "document".to_owned(),
        ("AXImage", _) => "image".to_owned(),
        ("AXGroup", _) | ("AXSplitGroup", _) | ("AXLayoutArea", _) => "group".to_owned(),
        ("AXList", _) | ("AXTable", _) | ("AXOutline", _) => "list".to_owned(),
        ("AXToolbar", _) => "toolbar".to_owned(),
        ("AXScrollArea", _) => "scrollArea".to_owned(),
        ("AXWindow", _) => "window".to_owned(),
        _ => {
            let bare = role.strip_prefix("AX").unwrap_or(role);
            let mut chars = bare.chars();
            chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
        }
    }
}

fn actions_for(role: &str) -> Vec<String> {
    if is_text_role(role) {
        return vec!["setValue".to_owned(), "focus".to_owned(), "press".to_owned()];
    }
    if is_interactive_role(role) {
        return vec!["press".to_owned(), "focus".to_owned()];
    }
    Vec::new()
}

fn read_node(element: &Node, names: &CFArray, path: Vec<u32>) -> Option<(NativeNode, Vec<Node>)> {
    let values = element.fields(names)?;
    let field = |index: usize| values.get(index);
    let role_raw = as_text(field(0).as_deref()).unwrap_or_default();
    let subrole = as_text(field(1).as_deref()).unwrap_or_default();
    let role = role_name(&role_raw, &subrole);
    let title = as_text(field(2).as_deref()).unwrap_or_default();
    let description = as_text(field(3).as_deref()).unwrap_or_default();
    let raw_value = as_text(field(4).as_deref());
    let name = if !title.trim().is_empty() {
        title
    } else if !description.trim().is_empty() {
        description
    } else if role == "text" || role == "heading" {
        raw_value.clone().unwrap_or_default()
    } else {
        String::new()
    };
    let origin = field(7).and_then(|value| ax_value::<CGPoint>(&value, AX_VALUE_POINT)).unwrap_or_default();
    let size = field(8).and_then(|value| ax_value::<CGSize>(&value, AX_VALUE_SIZE)).unwrap_or_default();
    let children = field(9).map(|value| nodes_in(&value)).unwrap_or_default();
    let node = NativeNode {
        path,
        actions: actions_for(&role),
        value: if is_text_role(&role) { raw_value } else { None },
        role,
        name,
        bounds: Bounds { x: origin.x, y: origin.y, width: size.width, height: size.height },
        enabled: as_flag(field(5).as_deref()).unwrap_or(true),
        focused: as_flag(field(6).as_deref()).unwrap_or(false),
        identity: Some(ElementId(element.0.clone())),
    };
    Some((node, children))
}

fn keep(node: &NativeNode, interactive_only: bool) -> bool {
    if is_interactive_role(&node.role) || node.focused {
        return true;
    }
    !interactive_only && matches!(node.role.as_str(), "text" | "heading" | "image") && !node.name.trim().is_empty()
}

struct Walk<'a> {
    names: &'a CFArray,
    limits: &'a SnapshotLimits,
    ancestors: Vec<CFRetained<CFType>>,
    out: Vec<NativeNode>,
}

impl Walk<'_> {
    fn loops_back(&self, child: &Node) -> bool {
        self.ancestors.iter().any(|ancestor| **ancestor == *child.0)
    }

    fn visit(&mut self, element: &Node, path: Vec<u32>, depth: u32) {
        if self.out.len() >= self.limits.max_nodes {
            return;
        }
        let Some((node, children)) = read_node(element, self.names, path.clone()) else {
            return;
        };
        let depth = next_depth(depth, &node.role, &node.name);
        if !path.is_empty() && keep(&node, self.limits.interactive_only) {
            self.out.push(node);
        }
        if depth >= self.limits.max_depth || path.len() as u32 >= MAX_RAW_DEPTH {
            return;
        }
        self.ancestors.push(element.0.clone());
        for (index, child) in children.into_iter().enumerate() {
            if self.out.len() >= self.limits.max_nodes {
                break;
            }
            if self.loops_back(&child) {
                continue;
            }
            let mut next = path.clone();
            next.push(u32::try_from(index).unwrap_or(u32::MAX));
            self.visit(&child, next, depth);
        }
        self.ancestors.pop();
    }
}

fn walk(root: &Node, names: &CFArray, limits: &SnapshotLimits) -> Vec<NativeNode> {
    let mut walk = Walk { names, limits, ancestors: Vec::new(), out: Vec::new() };
    walk.visit(root, Vec::new(), 0);
    walk.out
}

fn awaken(app: &Node, pid: i32) -> bool {
    let mut awakened = AWAKENED.lock().unwrap_or_else(PoisonError::into_inner);
    let set = awakened.get_or_insert_with(HashSet::new);
    if set.contains(&pid) {
        return false;
    }
    set.insert(pid);
    let flag: &CFType = CFBoolean::new(true).as_ref();
    app.set("AXManualAccessibility", flag) == 0
}

fn window_element(native: &NativeWindow) -> Result<(Node, bool), NativeError> {
    if !accessibility::is_trusted() {
        return Err(NativeError::NoAccess);
    }
    let pid = i32::try_from(native.pid).map_err(|_| NativeError::WindowGone)?;
    let app = Node::application(pid).ok_or(NativeError::WindowGone)?;
    let awakened = awaken(&app, pid);
    let windows = match app.copy("AXWindows") {
        Ok(value) => value,
        Err(AX_ERROR_INVALID_ELEMENT) => return Err(NativeError::WindowGone),
        Err(_) => return Err(NativeError::Unsupported),
    };
    let Some(array) = windows.downcast_ref::<CFArray>() else {
        return Err(NativeError::Unsupported);
    };
    let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
    let target = u32::try_from(native.id).ok();
    let mut fallback = None;
    for window in array.iter().map(Node) {
        if window.window_number() == target && target.is_some() {
            return Ok((window, awakened));
        }
        if fallback.is_none() && window.copy("AXTitle").ok().as_deref().and_then(|t| as_text(Some(t))).as_deref() == Some(native.title.as_str()) {
            fallback = Some(window);
        }
    }
    fallback.map(|window| (window, awakened)).ok_or(NativeError::WindowGone)
}

fn field_names() -> CFRetained<CFArray<CFString>> {
    let names: Vec<CFRetained<CFString>> = FIELDS.iter().map(|name| CFString::from_str(name)).collect();
    CFArray::from_retained_objects(&names)
}

pub(crate) fn snapshot(native: &NativeWindow, limits: &SnapshotLimits) -> Result<Vec<NativeNode>, NativeError> {
    let (root, awakened) = window_element(native)?;
    let names = field_names();
    let mut nodes = walk(&root, names.as_opaque(), limits);
    if awakened && nodes.len() < SPARSE_TREE {
        for _ in 0..ELECTRON_WARMUP_TRIES {
            thread::sleep(ELECTRON_WARMUP);
            nodes = walk(&root, names.as_opaque(), limits);
            if nodes.len() >= SPARSE_TREE {
                break;
            }
        }
    }
    Ok(nodes)
}

fn act_status(status: i32) -> Result<(), NativeError> {
    match status {
        0 => Ok(()),
        AX_ERROR_INVALID_ELEMENT => Err(NativeError::Stale),
        AX_ERROR_ACTION_UNSUPPORTED | AX_ERROR_ATTRIBUTE_UNSUPPORTED => Err(NativeError::Unsupported),
        other => Err(NativeError::Failed(format!("The accessibility action failed (AXError {other})."))),
    }
}

pub(crate) fn act(native: &NativeWindow, target: &RefTarget, action: &NativeAction) -> Result<(), NativeError> {
    let (root, _) = window_element(native)?;
    let element = locate(root, &target.path, Node::children).ok_or(NativeError::Stale)?;
    let names = field_names();
    let (current, _) = read_node(&element, names.as_opaque(), target.path.clone()).ok_or(NativeError::Stale)?;
    if !still_matches(target, native, &current) {
        return Err(NativeError::Stale);
    }
    match action {
        NativeAction::Press => act_status(element.perform("AXPress")),
        NativeAction::Focus => {
            let flag: &CFType = CFBoolean::new(true).as_ref();
            act_status(element.set("AXFocused", flag))
        }
        NativeAction::SetValue(text) => {
            let value = CFString::from_str(text);
            let value: &CFType = value.as_ref();
            act_status(element.set("AXValue", value))
        }
    }
}

#[cfg(test)]
pub(crate) fn static_texts(native: &NativeWindow) -> Vec<String> {
    let Ok((root, _)) = window_element(native) else {
        return Vec::new();
    };
    let mut texts = Vec::new();
    let mut stack = vec![root];
    let mut visited = 0;
    while let Some(node) = stack.pop() {
        visited += 1;
        if visited > 2000 {
            break;
        }
        if node.copy("AXRole").ok().and_then(|role| as_text(Some(&role))).as_deref() == Some("AXStaticText") {
            texts.extend(node.copy("AXValue").ok().and_then(|value| as_text(Some(&value))));
        }
        stack.extend(node.children());
    }
    texts
}

pub(crate) fn capture(native: &NativeWindow) -> Result<(u32, u32, Vec<u8>), NativeError> {
    if !screen_capture::has_access() {
        return Err(NativeError::NoAccess);
    }
    let id = u32::try_from(native.id).map_err(|_| NativeError::WindowGone)?;
    let shot = screen_capture::capture_window(id, 1.0, true).ok_or(NativeError::WindowGone)?;
    Ok((shot.width, shot.height, shot.rgba))
}

#[cfg(test)]
mod tests {
    use super::{role_name, ElementId};
    use objc2_core_foundation::{CFRetained, CFString, CFType};

    fn id(text: &str) -> ElementId {
        let value: CFRetained<CFType> = CFString::from_str(text).into();
        ElementId(value)
    }

    #[test]
    fn element_ids_compare_by_cf_equality() {
        assert_eq!(id("button-7"), id("button-7"));
        assert_ne!(id("button-7"), id("button-8"));
    }

    #[test]
    fn maps_ax_roles_to_shared_role_names() {
        assert_eq!(role_name("AXButton", ""), "button");
        assert_eq!(role_name("AXCheckBox", "AXSwitch"), "switch");
        assert_eq!(role_name("AXRadioButton", "AXTabButton"), "tab");
        assert_eq!(role_name("AXTextArea", ""), "textArea");
        assert_eq!(role_name("AXSplitter", ""), "splitter");
    }
}
