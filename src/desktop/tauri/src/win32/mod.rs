pub(crate) mod desktop_ax;
pub(crate) mod desktop_duplication;
pub(crate) mod desktop_layer;
pub(crate) mod display_config;
pub(crate) mod graphics_capture;
pub(crate) mod input;
pub(crate) mod keep_awake;
pub(crate) mod managed_windows;
pub(crate) mod ocr;
pub(crate) mod ocr_worker;
pub(crate) mod video_writer;
pub(crate) mod webview_shared_buffer;
pub(crate) mod win_key_hook;
pub(crate) mod window_frame;

#[allow(unused_imports)]
pub(crate) use fuyu_platform::win32::{
    app_activation,
    audio,
    audio_capture,
    audio_outputs,
    ble_battery,
    brightness,
    browser_url,
    capture_targets,
    chinese,
    clipboard,
    com,
    console_host,
    credentials,
    desktop,
    devnode,
    dpapi,
    dwm,
    file_version,
    hotkey,
    icon,
    job,
    known_folder,
    memory_trim,
    message_box,
    message_window,
    monitor_ddc,
    named_mutex,
    native_osd,
    network_status,
    notification_state,
    ole,
    parent_console,
    power,
    power_actions,
    private_memory,
    process,
    process_env,
    process_memory,
    process_times,
    process_tree,
    radios,
    registry,
    screen_capture,
    session,
    session_end,
    share,
    shell_hook,
    shell_registry,
    sibling_island,
    sound,
    system_stats,
    taskbar,
    taskbar_shell,
    taskbar_slot,
    taskbar_uia,
    tree_watch,
    uia_links,
    uia_list,
    uia_orca,
    uia_selection,
    uia_tabs,
    url_protocol,
    video_trim,
    wallpaper,
    webview_crash,
    webview_drop,
    webview_memory,
    webview_scale,
    webview_suspend,
    webview_visibility,
    window,
    window_position_guard,
    winhttp_proxy,
    z_order,
};
