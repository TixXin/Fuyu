pub(crate) mod desktop_ax;
pub(crate) mod desktop_layer;
pub(crate) mod dock_badges;
pub(crate) mod drag_grid;
pub(crate) mod input;
pub(crate) mod island_glass;
pub(crate) mod island_panel;
pub(crate) mod keep_awake;
pub(crate) mod managed_windows;
pub(crate) mod notch;
pub(crate) mod preview_panel;
pub(crate) mod quick_look;
pub(crate) mod screen_capture;
pub(crate) mod share;
pub(crate) mod tray_panel;
pub(crate) mod webview_frame_rate;
pub(crate) mod webview_processes;
pub(crate) mod window_frame;

#[allow(unused_imports)]
pub(crate) use fuyu_platform::macos::{
    accessibility,
    app_icon,
    appearance,
    apps,
    asset_writer,
    audio,
    audio_devices,
    audio_samples,
    ble_battery,
    bluetooth,
    bluetooth_access,
    brightness,
    camera,
    capture_targets,
    control_frames,
    desktop,
    display_name,
    fullscreen,
    haptic,
    hid_battery,
    hotkeys,
    icon,
    job,
    keychain,
    login_item,
    memory_processes,
    microphone,
    network,
    network_status,
    notifications,
    ocr,
    ocr_worker,
    pac,
    page_buffer,
    pasteboard,
    pixel_frames,
    power,
    power_actions,
    private_memory,
    proc_info,
    process,
    process_env,
    process_name,
    process_times,
    process_tree,
    quit_event,
    radios,
    screen_stream,
    session,
    sibling_island,
    sound,
    spaces,
    system_stats,
    terminal_tabs,
    top_space,
    tree_watch,
    webview_crash,
};
