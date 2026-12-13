mod agent_approval;
#[cfg(target_os = "macos")]
mod app_identity;
mod agent_status;
mod app_notices;
mod bluetooth_access;
mod calendar;
mod caps_lock;
mod cc_connect;
mod claude_usage;
mod clipboard_history;
mod companion_windows;
mod custom_fonts;
#[cfg_attr(not(windows), path = "coexist/unsupported.rs")]
mod coexist;
mod computer_control;
mod dev_lane;
mod desktop_widgets;
mod device_events;
#[cfg_attr(target_os = "macos", path = "device_use/macos.rs")]
mod device_use;
#[cfg(any(debug_assertions, test))]
mod emit_diagnostics;
mod file_shelf;
mod fs_write;
mod home_dir;
mod im_sources;
mod integration_health;
mod island;
mod kernel;
mod local_api;
mod lyrics;
mod media_control;
mod messages_plugin;
#[cfg(windows)]
mod messenger_activation;
mod notification_diagnostics;
mod ocr_language;
mod onboarding_window;
mod pets;
mod phone_push;
mod plugin_kernel;
mod plugin_try_window;
mod profile;
mod mail;
mod mcp_client;
#[cfg_attr(target_os = "macos", path = "qq_notifications/macos.rs")]
mod qq_notifications;
mod recording;
mod reset_feed;
#[cfg_attr(not(windows), path = "rename_migration/unsupported.rs")]
mod rename_migration;
mod screenshot;
mod settings_file;
mod settings_window;
mod shell_integration;
mod side_dock;
mod shortcut_capture;
#[cfg_attr(not(any(windows, target_os = "macos")), path = "ssh_tunnel/unsupported.rs")]
mod ssh_tunnel;
mod startup_trace;
mod sync;
mod system;
mod system_levels;
mod system_widgets;
mod theme_market;
#[cfg_attr(not(windows), path = "taskbar_host/unsupported.rs")]
mod taskbar_host;
#[cfg_attr(not(windows), path = "taskbar_lyrics/unsupported.rs")]
mod taskbar_lyrics;
mod timer;
#[cfg(any(windows, test))]
mod toast_notifications;
mod todos;
mod translation;
mod tray;
mod tray_menu;
#[cfg(target_os = "macos")]
mod tray_mark;
mod tray_visibility;
mod uninstall_cleanup;
mod user_error;
mod voice_input;
#[cfg_attr(not(windows), path = "wallpaper/unsupported.rs")]
mod wallpaper;
mod webview_gpu;
#[cfg_attr(target_os = "macos", path = "webview_recovery_macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "webview_recovery_unsupported.rs")]
mod webview_recovery;
#[cfg_attr(not(windows), path = "webview_visibility_unsupported.rs")]
mod webview_visibility;
mod webview_frame_rate;
#[cfg_attr(not(windows), path = "webview_memory_unsupported.rs")]
mod webview_memory;
#[cfg_attr(not(windows), path = "webview_scale_unsupported.rs")]
mod webview_scale;
#[cfg_attr(target_os = "macos", path = "wechat_reminders/macos.rs")]
mod wechat_reminders;
#[cfg(target_os = "macos")]
mod macos;
mod platform;
mod platform_support;
#[cfg(windows)]
mod win32;

use tauri::{Manager, WindowEvent};

macro_rules! collect_commands {
    ([$($done:tt)*]) => {
        tauri::generate_handler![$($done)*]
    };
    ([$($done:tt)*] $module:ident $(; $rest:ident)*) => {
        $module::tauri_commands!(collect_commands [$($done)*] $($rest);*)
    };
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    home_dir::panic_log::install();
    #[cfg(target_os = "macos")]
    if let Some(code) = macos::ocr_worker::run_from_args() {
        std::process::exit(code);
    }
    #[cfg(windows)]
    if let Some(code) = win32::ocr_worker::run_from_args() {
        std::process::exit(code);
    }
    if uninstall_cleanup::maybe_run_from_args() {
        std::process::exit(0);
    }
    let mut context = tauri::generate_context!();
    if let Some(identifier) = notification_diagnostics::verification_identifier() {
        context.config_mut().identifier = identifier;
    }
    if let Some(lane) = dev_lane::lane() {
        context.config_mut().identifier = dev_lane::identifier(lane);
        dev_lane::before_start(lane);
        #[cfg(target_os = "macos")]
        dev_lane::separate_webview_storage(lane);
    }
    let migrate = context.config().identifier == rename_migration::NEW_IDENTIFIER;
    if migrate {
        rename_migration::before_start();
    }
    home_dir::init(&context.config().identifier);
    if let Some(code) = profile::cli::run_from_args(home_dir::current()) {
        std::process::exit(code);
    }
    let early_home = std::env::var_os("FUYU_HOME")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| home_dir::app_data_dir(&context.config().identifier));
    startup_trace::boot(early_home.as_deref());
    startup_trace::measure("rust.boot", "webview_gpu.apply_startup_args", || {
        webview_gpu::apply_startup_args(&context.config().identifier);
    });
    if let Some(dir) = home_dir::app_data_dir(&context.config().identifier) {
        sync::device::init(dir);
    }
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());
    let result = builder
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(batch) = shell_integration::find_in_args(args.iter().skip(1), Some(std::path::Path::new(&cwd))) {
                shell_integration::open(app, batch, false);
            } else if let Some(request) = profile::find_in_args(args.iter().skip(1), Some(std::path::Path::new(&cwd))) {
                profile::open(app, request, false);
            } else if let Some(package) = plugin_kernel::package_open::find_in_args(args.iter().skip(1), Some(std::path::Path::new(&cwd))) {
                plugin_kernel::package_open::open(app, package, false);
            } else if let Some(request) = plugin_kernel::action_link::find_in_args(args.iter().skip(1), Some(std::path::Path::new(&cwd))) {
                plugin_kernel::action_link::open(app, request, false);
            } else if let Some(plugin) = plugin_kernel::market_link::find_in_args(args.iter().skip(1)) {
                plugin_kernel::market_link::open(app, plugin, false);
            } else if let Some(link) = plugin_kernel::plugin_link::find_in_args(args.iter().skip(1)) {
                plugin_kernel::plugin_link::open(app, link);
            } else {
                tray_visibility::reopen(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol(clipboard_history::image_protocol::SCHEME, |_context, request, responder| {
            tauri::async_runtime::spawn_blocking(move || responder.respond(clipboard_history::image_protocol::respond(&request)));
        })
        .register_asynchronous_uri_scheme_protocol(plugin_kernel::protocol::SCHEME, |_context, request, responder| {
            tauri::async_runtime::spawn_blocking(move || responder.respond(plugin_kernel::respond(&request)));
        })
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                island::entry::page_gone(webview.label());
            }
            startup_trace::mark_window(webview.label(), "page_loaded");
            webview_recovery::attach(webview);
            webview_memory::page_loaded(webview);
            webview_visibility::attach(webview);
            webview_scale::attach(webview);
            island::apply_initial_file_drop(webview);
            if let Some(window) = webview.app_handle().get_webview_window(webview.label()) {
                recording::apply_to_window(&window);
            }
        })
        .on_window_event(|window, event| {
            if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
                webview_scale::follow(window, *scale_factor);
            }
            if window.label() == translation::WINDOW_LABEL
                || window.label() == clipboard_history::POPUP_WINDOW_LABEL
                || window.label() == clipboard_history::preview_window::WINDOW_LABEL
            {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
                return;
            }
            if window.label().starts_with(screenshot::WINDOW_PREFIX) {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    screenshot::cancel(window.app_handle());
                }
                return;
            }
            if window.label().starts_with(screenshot::PIN_PREFIX) {
                if let WindowEvent::Destroyed = event {
                    screenshot::forget_pin(window.label());
                }
                return;
            }
            if window.label() != island::WINDOW_LABEL {
                return;
            }

            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if matches!(main_close_action(cfg!(target_os = "macos")), MainCloseAction::ExitApp) {
                    window.app_handle().exit(0);
                }
                return;
            }

            if let WindowEvent::Moved(position) = event {
                island::record_dragged_position(*position);
            }

            if let WindowEvent::Destroyed = event {
                island::entry::page_gone(window.label());
            }

        })
        .on_menu_event(|app, event| {
            #[cfg(target_os = "macos")]
            app_identity::handle_menu_event(app, event.id.as_ref());
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        })
        .setup(move |app| {
            startup_trace::attach_home(app.handle());
            #[cfg(debug_assertions)]
            emit_diagnostics::start(app.handle());
            startup_trace::measure("rust.setup", "update_backup.apply_pending_restore", || {
                system::update_backup::apply_pending_restore();
            });
            startup_trace::measure("rust.setup", "kernel.init", || {
                kernel::init(app.handle());
            });
            startup_trace::measure("rust.setup", "system.base_init", || {
                system::power_mode::init(app.handle());
                system::keep_awake::init(app.handle());
                system::download_mirrors::init(app.handle());
                system::proxy::init(app.handle());
            });
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            #[cfg(target_os = "macos")]
            app_identity::init(app.handle());
            startup_trace::measure("rust.setup", "tray.build_tray", || tray::build_tray(app))?;
            startup_trace::measure("rust.setup", "plugin_kernel.builtins.init", || {
                plugin_kernel::builtins::init(app.handle());
            });
            startup_trace::measure("rust.setup", "coexist.init", || {
                coexist::init(app.handle());
            });
            startup_trace::measure("rust.setup", "island.main_window", || {
                if let Ok(window) = island::main_window(app.handle()) {
                    startup_trace::mark_window(island::WINDOW_LABEL, "created");
                    #[cfg(target_os = "macos")]
                    if let Err(error) = macos::island_panel::make_panel(&window) {
                        eprintln!("failed to make the island a panel: {error}");
                    }
                    #[cfg(target_os = "macos")]
                    macos::island_panel::refresh_top_space(&window);
                    let stage = window.clone();
                    let sized = app.handle().run_on_main_thread(move || {
                        #[cfg(windows)]
                        if let Err(error) = island::position_guard::install(&stage) {
                            eprintln!("failed to guard island window position: {error}");
                        }
                        if let Err(error) = island::apply_stage_geometry(&stage, island::IslandWindowState::default(), false) {
                            eprintln!("failed to size and position island window: {error}");
                        }
                    });
                    if let Err(error) = sized {
                        eprintln!("failed to size and position island window: {error}");
                    }
                    island::start_window_watch(window.clone());
                    island::start_cursor_passthrough_loop(window);
                    #[cfg(target_os = "macos")]
                    island::space_switch::init(app.handle());
                }
            });
            startup_trace::measure("rust.setup", "todos.init", || {
                if let Err(error) = todos::init(app.handle()) {
                    eprintln!("failed to initialize the todo store: {error}");
                }
            });
            startup_trace::measure("rust.setup", "core_features.init", || {
                if let Err(error) = clipboard_history::init(app.handle()) {
                    eprintln!("failed to initialize clipboard history: {error}");
                }
                translation::init(app.handle());
                screenshot::init(app.handle());
                voice_input::init(app.handle());
                timer::init(app.handle());
                calendar::init(app.handle());
                claude_usage::init();
                if let Err(error) = file_shelf::init(app.handle()) {
                    eprintln!("failed to initialize the file shelf: {error}");
                }
            });
            let startup_shell = shell_integration::find_in_args(std::env::args_os().skip(1), std::env::current_dir().ok().as_deref());
            let startup_profile = if startup_shell.is_none() {
                profile::find_in_args(std::env::args_os().skip(1), std::env::current_dir().ok().as_deref())
            } else {
                None
            };
            let startup_package = plugin_kernel::package_open::find_in_args(std::env::args_os().skip(1), None);
            let startup_action = if startup_package.is_none() {
                plugin_kernel::action_link::find_in_args(std::env::args_os().skip(1), None)
            } else {
                None
            };
            let startup_market = if startup_package.is_none() && startup_action.is_none() {
                plugin_kernel::market_link::find_in_args(std::env::args().skip(1))
            } else {
                None
            };
            let startup_plugin_link = if startup_package.is_none() && startup_action.is_none() && startup_market.is_none() {
                plugin_kernel::plugin_link::find_in_args(std::env::args().skip(1))
            } else {
                None
            };
            let has_startup_link = startup_shell.is_some() || startup_profile.is_some() || startup_package.is_some() || startup_action.is_some() || startup_market.is_some() || startup_plugin_link.is_some();
            let defer = startup_trace::should_defer_startup();
            let immediate_plugin_host = startup_trace::should_start_plugin_host_immediately(has_startup_link, defer);
            if immediate_plugin_host {
                startup_trace::measure("rust.setup", "plugin_kernel.init", || {
                    if let Err(error) = plugin_kernel::init(app.handle()) {
                        eprintln!("failed to start the plugin platform v3 host: {error}");
                    }
                });
            }
            plugin_kernel::package_open::mark_started();
            shell_integration::mark_started();
            plugin_kernel::market_link::init();
            plugin_kernel::action_link::init();
            if let Some(batch) = startup_shell {
                shell_integration::open(app.handle(), batch, true);
            } else if let Some(request) = startup_profile {
                profile::open(app.handle(), request, true);
            } else if let Some(package) = startup_package {
                plugin_kernel::package_open::open(app.handle(), package, true);
            } else if let Some(request) = startup_action {
                plugin_kernel::action_link::open(app.handle(), request, true);
            } else if let Some(plugin) = startup_market {
                plugin_kernel::market_link::open(app.handle(), plugin, true);
            } else if let Some(link) = startup_plugin_link {
                plugin_kernel::plugin_link::open(app.handle(), link);
            }
            if defer {
                let deferred_app = app.handle().clone();
                let start_plugin_host = !immediate_plugin_host;
                let spawned = std::thread::Builder::new()
                    .name("fuyu-deferred-startup".into())
                    .spawn(move || {
                        let signaled = startup_trace::wait_for_first_frame_or_timeout();
                        startup_trace::mark(
                            "rust.deferred_start",
                            Some(if signaled { "first_frame".into() } else { "timeout".into() }),
                        );
                        run_deferred_startup(&deferred_app, migrate, start_plugin_host);
                        startup_trace::mark("rust.deferred_done", None);
                        startup_trace::flush();
                    });
                if let Err(error) = spawned {
                    eprintln!("failed to spawn deferred startup thread: {error}");
                    run_deferred_startup(app.handle(), migrate, !immediate_plugin_host);
                }
            } else {
                run_deferred_startup(app.handle(), migrate, !immediate_plugin_host);
            }
            startup_trace::mark("rust.setup_done", None);
            startup_trace::flush();
            Ok(())
        })
        .invoke_handler(collect_commands!([]
            file_shelf;
            coexist;
            local_api;
            plugin_kernel;
            theme_market;
            mail;
            mcp_client;
            wechat_reminders;
            qq_notifications;
            im_sources;
            app_notices;
            island;
            todos;
            system;
            agent_status;
            calendar;
            agent_approval;
            claude_usage;
            reset_feed;
            device_use;
            ocr_language;
            device_events;
            bluetooth_access;
            media_control;
            lyrics;
            clipboard_history;
            custom_fonts;
            translation;
            screenshot;
            recording;
            voice_input;
            timer;
            settings_window;
            shell_integration;
            plugin_try_window;
            settings_file;
            kernel;
            profile;
            side_dock;
            sync;
            shortcut_capture;
            home_dir;
            startup_trace;
            onboarding_window;
            ssh_tunnel;
            phone_push;
            cc_connect;
            pets;
            platform_support;
            webview_frame_rate;
            webview_gpu;
            tray;
            tray_menu;
            tray_visibility;
            taskbar_host;
            taskbar_lyrics;
            system_levels;
            caps_lock;
            system_widgets;
            wallpaper;
            desktop_widgets
        ))
        .build(context)
        .map(|app| {
            app.run(|_app, event| match event {
                tauri::RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } if label == island::WINDOW_LABEL => {
                    kernel::outlet::refresh();
                    companion_windows::refresh();
                    system_levels::sync_native_osd();
                }
                tauri::RunEvent::Exit => {
                    startup_trace::shutdown();
                    plugin_kernel::shutdown();
                    system_levels::shutdown();
                    ssh_tunnel::shutdown();
                    agent_approval::shutdown();
                    clipboard_history::shutdown();
                    home_dir::before_exit();
                    wechat_reminders::shutdown();
                    desktop_widgets::shutdown();
                    system::keep_awake::shutdown();
                }
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Opened { urls } => {
                    let rest = plugin_kernel::package_open::open_opened_urls(_app, &urls);
                    let rest = plugin_kernel::action_link::open_opened_urls(_app, &rest);
                    let rest = plugin_kernel::plugin_link::open_opened_urls(_app, &rest);
                    let rest = shell_integration::open_opened_urls(_app, &rest);
                    if !rest.is_empty() {
                        plugin_kernel::market_link::open_opened_urls(_app, &rest);
                    }
                }
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { .. } => tray_visibility::reopen(_app),
                _ => {}
            })
        });
    if let Err(error) = result {
        eprintln!("error while running Fuyu: {error}");
        std::process::exit(1);
    }
}

fn run_deferred_startup(app: &tauri::AppHandle, migrate: bool, start_plugin_host: bool) {
    startup_trace::measure("rust.deferred", "sync.init", || {
        if let Err(error) = sync::init(app) {
            eprintln!("failed to initialize sync: {error}");
        }
    });
    startup_trace::measure("rust.deferred", "agent_approval.init", || {
        if let Err(error) = agent_approval::init(app) {
            eprintln!("failed to start the agent approval endpoint: {error}");
        }
    });
    if migrate {
        rename_migration::after_start(app.clone());
    }
    home_dir::after_start(app.clone());
    startup_trace::measure("rust.deferred", "local_api_and_bridges.init", || {
        if let Err(error) = local_api::init(app) {
            eprintln!("failed to initialize the local API: {error}");
        }
        if let Err(error) = ssh_tunnel::init(app) {
            eprintln!("failed to initialize the SSH proxy tunnel: {error}");
        }
        if let Err(error) = cc_connect::init(app) {
            eprintln!("failed to initialize cc-connect: {error}");
        }
    });
    if start_plugin_host {
        startup_trace::measure("rust.deferred", "plugin_kernel.init", || {
            if let Err(error) = plugin_kernel::init(app) {
                eprintln!("failed to start the plugin platform v3 host: {error}");
            }
        });
    }
    startup_trace::measure("rust.deferred", "notifications.init", || {
        mail::init();
        if let Err(error) = qq_notifications::init(app) {
            eprintln!("failed to initialize QQ notifications: {error}");
        }
        if let Err(error) = wechat_reminders::init(app) {
            eprintln!("failed to initialize WeChat reminders: {error}");
        }
        if let Err(error) = im_sources::init(app) {
            eprintln!("failed to initialize IM sources: {error}");
        }
        app_notices::init(app);
        messages_plugin::init(app);
        if let Err(error) = notification_diagnostics::start(app) {
            eprintln!("failed to initialize notification diagnostics: {error}");
        }
    });
    startup_trace::measure("rust.deferred", "system_watchers.init", || {
        system::fullscreen::start(app);
        system::startup::repair_in_background();
        system::agent_notifications::init(app);
        media_control::init(app);
        system_levels::init(app);
        caps_lock::init(app);
        agent_status::init();
        agent_status::start_background(app);
        device_events::init(app);
        companion_windows::init(app);
        system::update_background::init(app);
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainCloseAction {
    ExitApp,
    Ignore,
}

fn main_close_action(is_macos: bool) -> MainCloseAction {
    if is_macos {
        MainCloseAction::Ignore
    } else {
        MainCloseAction::ExitApp
    }
}

#[cfg(test)]
mod main_close_tests {
    use super::{main_close_action, MainCloseAction};

    #[test]
    fn main_close_exits_on_windows_and_ignores_on_macos() {
        assert_eq!(main_close_action(false), MainCloseAction::ExitApp);
        assert_eq!(main_close_action(true), MainCloseAction::Ignore);
    }
}
