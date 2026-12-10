use std::path::Path;

use super::orca::{self, ChatPlace};
use super::window_focus::FocusedWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChatFocusOutcome {
    Selected,
    WorktreeActivatedOnly,
    NotFound,
}

#[cfg(target_os = "macos")]
pub(super) fn select_chat(
    focused: &FocusedWindow,
    orca_exe: Option<&Path>,
    place: &ChatPlace,
) -> ChatFocusOutcome {
    use std::collections::VecDeque;
    use std::time::Duration;

    use crate::macos::{
        accessibility::{self, Element},
        apps,
    };

    const AX_TIMEOUT_SECONDS: f32 = 0.25;
    const POLL_INTERVAL: Duration = Duration::from_millis(50);
    const WEB_AREA_POLLS: usize = 5;
    const WORKTREE_POLLS: usize = 8;
    const TAB_POLLS: usize = 10;
    const WEB_AREA_NODE_LIMIT: usize = 128;
    const SIDEBAR_LOCATE_LIMIT: usize = 256;
    const SIDEBAR_NODE_LIMIT: usize = 1500;
    const TAB_NODE_LIMIT: usize = 2000;
    const MAX_DEPTH: usize = 20;
    const WORKSPACE_LIST_ID: &str = "workspace-list-region";

    fn find_web_area(element: &Element, depth: usize, budget: &mut usize) -> Option<Element> {
        if depth > 14 || *budget == 0 {
            return None;
        }
        *budget -= 1;
        if element.text("AXRole").as_deref() == Some("AXWebArea") {
            return Some(element.clone());
        }
        for child in element.children() {
            if let Some(found) = find_web_area(&child, depth + 1, budget) {
                return Some(found);
            }
        }
        None
    }

    fn collect_web_areas(app: &Element) -> Vec<(Element, Element)> {
        app.windows()
            .into_iter()
            .filter_map(|window| {
                let mut budget = WEB_AREA_NODE_LIMIT;
                let web = find_web_area(&window, 0, &mut budget)?;
                Some((window, web))
            })
            .collect()
    }

    fn find_sidebar(web: &Element) -> Option<Element> {
        let mut queue = VecDeque::from([(web.clone(), 0usize)]);
        let mut visited = 0usize;
        while let Some((element, depth)) = queue.pop_front() {
            visited += 1;
            if visited > SIDEBAR_LOCATE_LIMIT {
                break;
            }
            if element.text("AXDOMIdentifier").as_deref() == Some(WORKSPACE_LIST_ID) {
                return Some(element);
            }
            if depth < 10 {
                for child in element.children() {
                    queue.push_back((child, depth + 1));
                }
            }
        }
        None
    }

    fn find_sidebar_toggle(web: &Element) -> Option<Element> {
        let mut queue = VecDeque::from([(web.clone(), 0usize)]);
        let mut visited = 0usize;
        while let Some((element, depth)) = queue.pop_front() {
            visited += 1;
            if visited > SIDEBAR_LOCATE_LIMIT {
                break;
            }
            if element.text("AXRole").as_deref() == Some("AXButton") {
                let title = element.text("AXTitle").unwrap_or_default();
                let desc = element.text("AXDescription").unwrap_or_default();
                if orca::is_sidebar_toggle_label(&title) || orca::is_sidebar_toggle_label(&desc) {
                    return Some(element);
                }
            }
            if depth < 10 {
                for child in element.children() {
                    queue.push_back((child, depth + 1));
                }
            }
        }
        None
    }

    fn select_worktree_in_sidebar(sidebar: &Element, place: &ChatPlace) -> bool {
        if let Some(item) = find_worktree_item(sidebar, &place.worktree_id) {
            return press_worktree_item(&item);
        }
        let Some(repo) = place.repo.as_deref() else {
            return false;
        };
        let Some(project) = find_collapsed_project(sidebar, repo) else {
            return false;
        };
        if !project.perform("AXPress") {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
        find_worktree_item(sidebar, &place.worktree_id).is_some_and(|item| press_worktree_item(&item))
    }

    fn find_worktree_item(sidebar: &Element, worktree_id: &str) -> Option<Element> {
        let mut queue = VecDeque::from([(sidebar.clone(), 0usize)]);
        let mut visited = 0usize;
        while let Some((element, depth)) = queue.pop_front() {
            visited += 1;
            if visited > SIDEBAR_NODE_LIMIT {
                break;
            }
            if element
                .text("AXDOMIdentifier")
                .as_deref()
                .is_some_and(|dom_id| orca::worktree_dom_id_matches(dom_id, worktree_id))
            {
                return Some(element);
            }
            if depth < 16 {
                for child in element.children() {
                    let role = child.text("AXRole");
                    if matches!(role.as_deref(), Some("AXOutline" | "AXImage" | "AXPopUpButton")) {
                        continue;
                    }
                    queue.push_back((child, depth + 1));
                }
            }
        }
        None
    }

    fn find_collapsed_project(sidebar: &Element, repo: &str) -> Option<Element> {
        let mut queue = VecDeque::from([(sidebar.clone(), 0usize)]);
        let mut visited = 0usize;
        while let Some((element, depth)) = queue.pop_front() {
            visited += 1;
            if visited > SIDEBAR_NODE_LIMIT {
                break;
            }
            if element.text("AXRole").as_deref() == Some("AXButton")
                && element.boolean("AXExpanded") == Some(false)
            {
                let dom_id = element.text("AXDOMIdentifier").unwrap_or_default();
                let title = element.text("AXTitle").unwrap_or_default();
                if orca::project_dom_id_matches(&dom_id, &title, repo) {
                    return Some(element);
                }
            }
            if depth < 14 {
                for child in element.children() {
                    let role = child.text("AXRole");
                    if matches!(role.as_deref(), Some("AXOutline" | "AXImage" | "AXPopUpButton")) {
                        continue;
                    }
                    queue.push_back((child, depth + 1));
                }
            }
        }
        None
    }

    fn press_worktree_item(item: &Element) -> bool {
        if item.text("AXARIACurrent").as_deref() == Some("page") {
            return true;
        }
        let mut pressed = false;
        let mut queue = VecDeque::from([(item.clone(), 0usize)]);
        while let Some((element, depth)) = queue.pop_front() {
            if depth > 0 && element.text("AXSubrole").as_deref() == Some("AXApplicationGroup") {
                pressed = element.perform("AXPress");
                break;
            }
            if depth < 3 {
                for child in element.children() {
                    if child.text("AXRole").as_deref() == Some("AXGroup") {
                        queue.push_back((child, depth + 1));
                    }
                }
            }
        }
        if !pressed {
            pressed = item.perform("AXPress");
        }
        if !pressed {
            return false;
        }
        for _ in 0..WORKTREE_POLLS {
            if item.text("AXARIACurrent").as_deref() == Some("page") {
                return true;
            }
            std::thread::sleep(POLL_INTERVAL);
        }
        true
    }

    fn tab_static_texts(tab: &Element) -> Vec<String> {
        tab.children()
            .into_iter()
            .filter(|child| child.text("AXRole").as_deref() == Some("AXStaticText"))
            .filter_map(|child| child.text("AXValue").filter(|value| !value.is_empty()))
            .collect()
    }

    fn find_matching_tab(web: &Element, title: &str) -> Option<Element> {
        let mut queue = VecDeque::from([(web.clone(), 0usize)]);
        let mut visited = 0usize;
        let mut fuzzy_match: Option<Element> = None;
        while let Some((element, depth)) = queue.pop_front() {
            visited += 1;
            if visited > TAB_NODE_LIMIT {
                break;
            }
            if element.text("AXDOMIdentifier").as_deref() == Some(WORKSPACE_LIST_ID) {
                continue;
            }
            let role = element.text("AXRole");
            if role.as_deref() == Some("AXButton")
                && element
                    .text("AXRoleDescription")
                    .as_deref()
                    .is_some_and(|desc| desc.eq_ignore_ascii_case("sortable"))
            {
                let texts = tab_static_texts(&element);
                if orca::tab_title_matches_exact(&texts, title) {
                    return Some(element);
                }
                if fuzzy_match.is_none() && orca::tab_title_matches_fuzzy(&texts, title) {
                    fuzzy_match = Some(element);
                }
                continue;
            }
            if matches!(
                role.as_deref(),
                Some("AXStaticText" | "AXTextArea" | "AXImage" | "AXLink" | "AXList" | "AXOutline" | "AXTable")
            ) {
                continue;
            }
            if depth < MAX_DEPTH {
                for child in element.children() {
                    queue.push_back((child, depth + 1));
                }
            }
        }
        fuzzy_match
    }

    if !accessibility::is_trusted() {
        return if orca_exe.is_some_and(|exe| orca::activate_worktree(exe, &place.worktree_id)) {
            ChatFocusOutcome::WorktreeActivatedOnly
        } else {
            ChatFocusOutcome::NotFound
        };
    }
    let Ok(pid) = i32::try_from(focused.process_id) else {
        return ChatFocusOutcome::NotFound;
    };
    let Some(app) = Element::application_with_timeout(pid, AX_TIMEOUT_SECONDS) else {
        return ChatFocusOutcome::NotFound;
    };
    let _ = app.set_boolean("AXManualAccessibility", true);

    let mut pairs = collect_web_areas(&app);
    for _ in 0..WEB_AREA_POLLS {
        if !pairs.is_empty() {
            break;
        }
        std::thread::sleep(POLL_INTERVAL);
        pairs = collect_web_areas(&app);
    }
    if pairs.is_empty() {
        return if orca_exe.is_some_and(|exe| orca::activate_worktree(exe, &place.worktree_id)) {
            ChatFocusOutcome::WorktreeActivatedOnly
        } else {
            ChatFocusOutcome::NotFound
        };
    }

    let mut worktree_switched = false;
    for (window, web) in &pairs {
        let mut switched_here = false;
        if let Some(sidebar) = find_sidebar(web) {
            switched_here = select_worktree_in_sidebar(&sidebar, place);
        } else if let Some(tab) = find_matching_tab(web, &place.title) {
            let _ = window.raise_window();
            let _ = apps::activate_main_window(pid);
            if tab.perform("AXPress") {
                return ChatFocusOutcome::Selected;
            }
        }
        if !switched_here && !worktree_switched {
            switched_here = orca_exe.is_some_and(|exe| orca::activate_worktree(exe, &place.worktree_id));
        }
        if !switched_here && find_sidebar(web).is_none() {
            if let Some(toggle) = find_sidebar_toggle(web) {
                if toggle.perform("AXPress") {
                    for _ in 0..WEB_AREA_POLLS {
                        std::thread::sleep(POLL_INTERVAL);
                        if let Some(sidebar) = find_sidebar(web) {
                            switched_here = select_worktree_in_sidebar(&sidebar, place);
                            break;
                        }
                    }
                }
            }
        }
        worktree_switched |= switched_here;

        let attempts = if switched_here { TAB_POLLS } else { 1 };
        for attempt in 0..attempts {
            if let Some(tab) = find_matching_tab(web, &place.title) {
                let _ = window.raise_window();
                let _ = apps::activate_main_window(pid);
                if tab.perform("AXPress") {
                    return ChatFocusOutcome::Selected;
                }
            }
            if attempt + 1 < attempts {
                std::thread::sleep(POLL_INTERVAL);
            }
        }
    }

    if worktree_switched {
        ChatFocusOutcome::WorktreeActivatedOnly
    } else {
        ChatFocusOutcome::NotFound
    }
}

#[cfg(windows)]
pub(super) fn select_chat(
    focused: &FocusedWindow,
    orca_exe: Option<&Path>,
    place: &ChatPlace,
) -> ChatFocusOutcome {
    use crate::win32;

    let mut worktree_switched = win32::uia_orca::select_worktree(
        focused.window,
        |dom_id| orca::worktree_dom_id_matches(dom_id, &place.worktree_id),
        |dom_id, title| {
            place
                .repo
                .as_deref()
                .is_some_and(|repo| orca::project_dom_id_matches(dom_id, title, repo))
        },
    );
    if !worktree_switched {
        worktree_switched = orca_exe.is_some_and(|exe| orca::activate_worktree(exe, &place.worktree_id));
    }
    if !worktree_switched && win32::uia_orca::toggle_sidebar(focused.window, orca::is_sidebar_toggle_label) {
        worktree_switched = win32::uia_orca::select_worktree(
            focused.window,
            |dom_id| orca::worktree_dom_id_matches(dom_id, &place.worktree_id),
            |dom_id, title| {
                place
                    .repo
                    .as_deref()
                    .is_some_and(|repo| orca::project_dom_id_matches(dom_id, title, repo))
            },
        );
    }
    let selected = win32::uia_orca::select_sortable_tab(
        focused.window,
        |texts| orca::tab_title_matches_exact(texts, &place.title),
        |texts| orca::tab_title_matches_fuzzy(texts, &place.title),
        worktree_switched,
    );
    if selected {
        ChatFocusOutcome::Selected
    } else if worktree_switched {
        ChatFocusOutcome::WorktreeActivatedOnly
    } else {
        ChatFocusOutcome::NotFound
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) fn select_chat(
    _focused: &FocusedWindow,
    _orca_exe: Option<&Path>,
    _place: &ChatPlace,
) -> ChatFocusOutcome {
    ChatFocusOutcome::NotFound
}
