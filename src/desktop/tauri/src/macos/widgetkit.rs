use std::path::{Path, PathBuf};

extern "C" {
    fn fuyu_widgetkit_reload_timelines(kind_ptr: *const u8, kind_len: usize);
    fn fuyu_widgetkit_app_group_container(
        group_ptr: *const u8,
        group_len: usize,
        out_ptr: *mut u8,
        out_cap: usize,
    ) -> usize;
    fn fuyu_widgetkit_register_darwin_observer(callback: extern "C" fn());
}

pub(crate) fn reload_timelines(kind: Option<&str>) {
    match kind {
        Some(name) if !name.is_empty() => unsafe {
            fuyu_widgetkit_reload_timelines(name.as_ptr(), name.len());
        },
        _ => unsafe {
            fuyu_widgetkit_reload_timelines(std::ptr::null(), 0);
        },
    }
}

pub(crate) fn app_group_container(group_id: Option<&str>) -> Option<PathBuf> {
    let mut buf = vec![0_u8; 2048];
    let (ptr, len) = match group_id {
        Some(g) if !g.is_empty() => (g.as_ptr(), g.len()),
        _ => (std::ptr::null(), 0),
    };
    let written = unsafe { fuyu_widgetkit_app_group_container(ptr, len, buf.as_mut_ptr(), buf.len()) };
    if written == 0 || written > buf.len() {
        return None;
    }
    let text = std::str::from_utf8(&buf[..written]).ok()?;
    Some(PathBuf::from(text))
}

pub(crate) fn resolve_shared_widget_dir(fuyu_home: &Path) -> PathBuf {
    if let Ok(override_dir) = std::env::var("FUYU_WIDGET_SHARED_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let env_group = std::env::var("FUYU_WIDGET_APP_GROUP").ok();
    if let Some(container) = app_group_container(env_group.as_deref()) {
        return container.join("fuyu-widgets");
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("Library/Application Support/com.tixxin.fuyu.widgets-dev");
        }
    }
    fuyu_home.join("widgets-shared")
}

pub(crate) fn register_darwin_observer(callback: extern "C" fn()) {
    unsafe {
        fuyu_widgetkit_register_darwin_observer(callback);
    }
}
