use std::sync::Arc;

use crate::plugin_kernel::builtins::{self, Background};

use super::{approval_hotkeys, remote_sessions, PLUGIN_ID};

pub(super) const REMOTE: &str = "remote";
pub(super) const HOTKEYS: &str = "hotkeys";

pub(super) fn switched_on() -> bool {
    builtins::is_enabled(PLUGIN_ID)
}

struct Remote;

impl Background for Remote {
    fn start(&self) -> Result<(), String> {
        Ok(())
    }

    fn stop(&self) {
        remote_sessions::close_all();
    }

    fn running(&self) -> bool {
        remote_sessions::connected()
    }
}

struct Hotkeys {
    repair_hooks: Arc<dyn Fn() + Send + Sync>,
}

impl Hotkeys {
    fn shell() -> Self {
        Self { repair_hooks: Arc::new(super::ensure_hooks_repaired) }
    }

    fn run_start(&self, start_hotkeys: impl FnOnce(), start_workers: impl FnOnce()) {
        start_hotkeys();
        start_workers();
        (self.repair_hooks)();
    }
}

impl Background for Hotkeys {
    fn start(&self) -> Result<(), String> {
        self.run_start(approval_hotkeys::start, super::start_workers);
        Ok(())
    }

    fn stop(&self) {
        approval_hotkeys::stop();
        super::stop_workers();
    }

    fn running(&self) -> bool {
        approval_hotkeys::running() || super::workers_running()
    }
}

pub(super) fn register() {
    fuyu_kernel::agent_status::env::register_shell_env(fuyu_kernel::agent_status::env::AgentStatusShellEnv {
        dev_lane: crate::dev_lane::lane,
        real_home: crate::home_dir::real_home,
        open_url: |url| tauri_plugin_opener::open_url(url, None::<&str>).is_ok(),
        is_browser: crate::system::browsers::is_browser,
        agent_switched_on: switched_on,
        read_disabled_plugins: crate::plugin_kernel::builtins::read_disabled,
        emit_to_plugin_host: |name, payload| {
            crate::kernel::send(crate::kernel::events::Target::PluginHost, name, payload);
        },
        notify_host_changed: super::host::notify_changed,
        wake_notices: super::wake_runner,
        game_quiet: crate::kernel::shell::game_quiet,
        send_bark: |settings, title, body| tauri::async_runtime::block_on(super::quota::send_bark(settings, title, body)),
        apply_codex_proxy: apply_codex_proxy_from_shell,
        apply_prices_proxy: apply_prices_proxy_from_shell,
    });
    let items: [(&str, Arc<dyn Background>); 2] = [(REMOTE, Arc::new(Remote)), (HOTKEYS, Arc::new(Hotkeys::shell()))];
    for (name, background) in items {
        if let Err(error) = builtins::register(PLUGIN_ID, name, background) {
            eprintln!("[plugins-v3] {error}");
        }
    }
}

fn apply_codex_proxy_from_shell(builder: reqwest::ClientBuilder) -> Option<reqwest::ClientBuilder> {
    let configured_proxy = builtins::config("claude-usage")
        .get("proxy")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if let Some(raw_proxy) = configured_proxy {
        let normalized = if raw_proxy.contains("://") {
            raw_proxy
        } else {
            format!("http://{raw_proxy}")
        };
        match reqwest::Url::parse(&normalized)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h"))
            .and_then(|url| reqwest::Proxy::all(url).ok())
        {
            Some(proxy) => Some(builder.proxy(proxy)),
            None => crate::system::proxy::apply_reqwest(builder).ok(),
        }
    } else {
        crate::system::proxy::apply_reqwest(builder).ok()
    }
}

fn apply_prices_proxy_from_shell(builder: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, String> {
    match crate::system::updater::reqwest_proxy().map_err(|error| error.to_string())? {
        Some(proxy) => Ok(builder.proxy(proxy)),
        None => Ok(builder),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    };

    use fuyu_kernel::builtins::{run_all, Background, Table};

    use crate::agent_approval::background::{APPROVALS, OPENCODE};

    #[test]
    fn the_agent_backgrounds_are_the_ones_listed_for_agents() {
        let catalog = crate::plugin_kernel::builtins::catalog();
        let agents = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID).expect("agents is a built-in plugin");
        let listed: Vec<&str> = agents.background.iter().flatten().map(String::as_str).collect();
        assert_eq!(listed, [APPROVALS, OPENCODE, super::REMOTE, super::HOTKEYS]);
    }

    #[test]
    fn stopping_remote_sessions_does_not_stop_host_watching() {
        let _guard = super::super::host::watch_test_lock();
        super::super::host::set_watching_for_test(true);
        super::Remote.stop();
        let still_watching = super::super::host::is_watching_for_test();
        super::super::host::set_watching_for_test(false);
        assert!(still_watching);
    }

    struct StubHotkeys(super::Hotkeys);

    impl Background for StubHotkeys {
        fn start(&self) -> Result<(), String> {
            self.0.run_start(|| {}, || {});
            Ok(())
        }

        fn stop(&self) {}

        fn running(&self) -> bool {
            false
        }
    }

    #[test]
    fn enabling_agents_at_runtime_runs_one_shot_hook_repair_once() {
        let repaired = Arc::new(AtomicBool::new(false));
        let count = Arc::new(AtomicUsize::new(0));
        let flag = Arc::clone(&repaired);
        let hits = Arc::clone(&count);
        let hotkeys = Arc::new(StubHotkeys(super::Hotkeys {
            repair_hooks: Arc::new(move || {
                super::super::repair_hooks_once(&flag, true, || {
                    hits.fetch_add(1, Ordering::SeqCst);
                });
            }),
        }));

        let mut disabled = BTreeSet::new();
        disabled.insert(super::PLUGIN_ID.to_owned());
        let mut table = Table::new(crate::plugin_kernel::builtins::catalog(), disabled);

        let on_register = table.register(super::PLUGIN_ID, super::HOTKEYS, hotkeys).unwrap();
        assert!(on_register.is_none());
        assert_eq!(count.load(Ordering::SeqCst), 0);

        run_all(table.set_enabled(super::PLUGIN_ID, true).unwrap());
        assert_eq!(count.load(Ordering::SeqCst), 1, "runtime enable must run one-shot hook repair");

        run_all(table.set_enabled(super::PLUGIN_ID, false).unwrap());
        run_all(table.set_enabled(super::PLUGIN_ID, true).unwrap());
        assert_eq!(count.load(Ordering::SeqCst), 1, "hook repair must only run once per process");
    }

    #[test]
    fn repair_hooks_once_skips_when_disallowed_until_allowed() {
        let flag = AtomicBool::new(false);
        let mut runs = 0;
        assert!(!super::super::repair_hooks_once(&flag, false, || runs += 1));
        assert_eq!(runs, 0);
        assert!(super::super::repair_hooks_once(&flag, true, || runs += 1));
        assert_eq!(runs, 1);
        assert!(!super::super::repair_hooks_once(&flag, true, || runs += 1));
        assert_eq!(runs, 1);
    }
}
