use fuyu_plugin::Cx;
use fuyu_plugin::Surface;
use fuyu_plugin::api::{Caller, Edit};
use fuyu_system_base::timer::{Cancel, Every, Pace, TimerV1};
use fuyu_system_input::clipboard::{Content as ClipContent, Write as ClipWrite};
use fuyu_system_machine::process::{MAX_TIMEOUT_MS, Run};

use crate::hosts::{CustomHost, parse_optional_port};
use crate::page::tunnel_port_key;
use crate::proxy::{self, CLASH_VERGE_PORT, WATCH_PROXY_MS, choice_with_adopted};
use crate::services::{BeforeV1, CopyBoardV1, DiskV1, ProxyNetV1, RunnerV1};
use crate::ssh_config::{parse_config_hosts_paced, read_text_paced, resolve_and_write};
use crate::tunnel::{
    self, LiveState, TunnelProblem, check_remote_port, parse_remote_port, ssh_args_with_config,
};
use crate::{Act, LoadedConfig, MAIN_PAGE, PROXY_TIMER, RETRY_PREFIX, SshHosts, UiNotice, UiProblem, old};

pub(crate) fn retry_timer_id(host: &str) -> String {
    format!("{RETRY_PREFIX}{host}")
}

pub(crate) fn edit_on_surfaces(cx: &mut Cx<Act>, key: &str, edit: Edit) {
    let main = Surface::page(MAIN_PAGE);
    if let Some(active) = cx.surface().cloned() {
        cx.edit(&active, key, edit.clone());
        if active != main && cx.is_visible(&main) {
            cx.edit(&main, key, edit);
        }
    } else {
        cx.edit(&main, key, edit);
    }
}

impl SshHosts {
    pub(crate) fn reload_ssh_config(&mut self, announce: bool, cx: &mut Cx<Act>) {
        self.screen.load_seq = self.screen.load_seq.saturating_add(1);
        let seq = self.screen.load_seq;
        let fs = cx.service::<DiskV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(
            async move {
                let dirs = fs.known_dirs(Caller::default(), ()).await.unwrap_or_default();
                let Some(home) = dirs.home else {
                    return LoadedConfig {
                        seq,
                        announce,
                        ssh_dir: None,
                        result: Ok(Vec::new()),
                    };
                };
                let clean = home.replace('\\', "/");
                let base = clean.trim_end_matches('/');
                if base.is_empty() {
                    return LoadedConfig {
                        seq,
                        announce,
                        ssh_dir: None,
                        result: Ok(Vec::new()),
                    };
                }
                let ssh_dir = format!("{base}/.ssh");
                let config_path = format!("{ssh_dir}/config");
                let mut pace = Pace::new(timer);
                let result = match read_text_paced(&*fs, &config_path, &mut pace).await {
                    Ok(None) => Ok(Vec::new()),
                    Ok(Some(text)) => Ok(parse_config_hosts_paced(&text, &mut pace).await),
                    Err(failure) => Err(failure.message),
                };
                LoadedConfig {
                    seq,
                    announce,
                    ssh_dir: Some(ssh_dir),
                    result,
                }
            },
            Act::ConfigLoaded,
        );
    }

    pub(crate) fn refresh_proxy(&mut self, cx: &mut Cx<Act>) {
        self.screen.proxy_seq = self.screen.proxy_seq.saturating_add(1);
        let seq = self.screen.proxy_seq;
        let choice = choice_with_adopted(cx, &self.screen.adopted_settings);
        let current = self.screen.proxy;
        let system = cx.system().to_owned();
        let fs = cx.service::<DiskV1>();
        let process = cx.service::<RunnerV1>();
        let net = cx.service::<ProxyNetV1>();
        cx.run(
            async move { proxy::detect(choice, current, &system, &*fs, &*process, &*net).await },
            move |found| Act::ProxyDetected(seq, found),
        );
    }

    pub(crate) fn start_import(&mut self, cx: &mut Cx<Act>) {
        if self.imported || self.screen.importing {
            return;
        }
        self.screen.importing = true;
        let legacy = cx.service::<BeforeV1>();
        let fs = cx.service::<DiskV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(old::fetch(legacy, fs, timer), Act::OldImported);
    }

    pub(crate) fn sync_proxy_timer(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.tunnels.any_enabled() || !self.screen.visible.is_empty();
        if wanted && !self.screen.proxy_timer_on {
            self.screen.proxy_timer_on = true;
            let timer = cx.service::<TimerV1>();
            cx.send(async move {
                timer
                    .every(
                        Caller::default(),
                        Every {
                            id: PROXY_TIMER.to_owned(),
                            millis: WATCH_PROXY_MS,
                        },
                    )
                    .await
            });
        } else if !wanted && self.screen.proxy_timer_on {
            self.screen.proxy_timer_on = false;
            let timer = cx.service::<TimerV1>();
            cx.send(async move {
                let _ = timer
                    .cancel(
                        Caller::default(),
                        Cancel {
                            id: PROXY_TIMER.to_owned(),
                        },
                    )
                    .await?;
                Ok(())
            });
        }
    }

    pub(crate) fn reconcile_tunnels(&mut self, force_port_switch: bool, cx: &mut Cx<Act>) {
        let local_port = self.screen.proxy.map_or(CLASH_VERGE_PORT, |found| found.port);
        let enabled_hosts: Vec<String> = self
            .tunnels
            .hosts
            .iter()
            .filter(|entry| entry.enabled)
            .map(|entry| entry.host.clone())
            .collect();
        for host in enabled_hosts {
            let needs_launch = match self.screen.runtime.get(&host) {
                None => true,
                Some(rt) => {
                    rt.state == LiveState::Off
                        || (force_port_switch && rt.local_port != Some(local_port))
                }
            };
            if needs_launch {
                self.launch_tunnel(&host, cx);
            }
        }
        self.sync_proxy_timer(cx);
    }

    pub(crate) fn launch_tunnel(&mut self, host: &str, cx: &mut Cx<Act>) {
        let Some(entry) = self.tunnels.get(host).filter(|item| item.enabled).cloned() else {
            return;
        };
        let local_port = self.screen.proxy.map_or(CLASH_VERGE_PORT, |found| found.port);
        let rt = self.screen.runtime.entry(host.to_owned()).or_default();
        rt.run_seq = rt.run_seq.saturating_add(1);
        let seq = rt.run_seq;
        rt.state = LiveState::Connecting;
        rt.started_ms = cx.now_ms();
        rt.local_port = Some(local_port);

        let retry_id = retry_timer_id(host);
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            let _ = timer.cancel(Caller::default(), Cancel { id: retry_id }).await?;
            Ok(())
        });

        let target = self.hosts.target(host);
        let config_name = format!("tunnel-{host}");
        let data_dir = cx.data_dir().trim_end_matches('/').to_owned();
        let host_owned = host.to_owned();
        let process = cx.service::<RunnerV1>();
        let fs = cx.service::<DiskV1>();
        cx.run(
            async move {
                let relative =
                    resolve_and_write(&*process, &*fs, &config_name, &target, None).await?;
                let config_path = if data_dir.is_empty() {
                    relative
                } else {
                    format!("{data_dir}/{relative}")
                };
                let args = ssh_args_with_config(
                    Some(&config_path),
                    entry.remote_port,
                    local_port,
                    &target.destination,
                );
                let run = Run {
                    program: "ssh".to_owned(),
                    args,
                    timeout_ms: Some(MAX_TIMEOUT_MS),
                    ..Run::default()
                };
                process
                    .run(Caller::default(), run)
                    .await
                    .map_err(|failure| format!("Failed to start ssh: {}", failure.message))
            },
            move |result| Act::TunnelExited {
                host: host_owned,
                seq,
                result,
            },
        );
    }

    pub(crate) fn stop_tunnel(&mut self, host: &str, cx: &mut Cx<Act>) {
        if let Some(rt) = self.screen.runtime.get_mut(host) {
            rt.run_seq = rt.run_seq.saturating_add(1);
            rt.state = LiveState::Off;
            rt.local_port = None;
            rt.failures = 0;
        }
        let retry_id = retry_timer_id(host);
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            let _ = timer.cancel(Caller::default(), Cancel { id: retry_id }).await?;
            Ok(())
        });
        self.sync_proxy_timer(cx);
    }

    pub(crate) fn enable_and_launch_tunnel(&mut self, host: &str, port: u16, cx: &mut Cx<Act>) {
        if let Err(problem) = self.tunnels.set(host, true, Some(port)) {
            self.screen.problem = Some(UiProblem::Tunnel(problem));
            return;
        }
        self.screen.problem = None;
        if let Some(rt) = self.screen.runtime.get_mut(host) {
            rt.draft_port = None;
            rt.invalid_port = false;
            rt.question = None;
            rt.failures = 0;
        }
        self.launch_tunnel(host, cx);
        self.sync_proxy_timer(cx);
    }

    pub(crate) fn begin_port_check(&mut self, host: &str, port: u16, cx: &mut Cx<Act>) {
        if self.tunnels.get(host).is_none() && self.tunnels.hosts.len() >= tunnel::MAX_TUNNELS {
            self.screen.problem = Some(UiProblem::Tunnel(TunnelProblem::TooMany(
                tunnel::MAX_TUNNELS,
            )));
            return;
        }
        self.screen.problem = None;
        let rt = self.screen.runtime.entry(host.to_owned()).or_default();
        rt.check_seq = rt.check_seq.saturating_add(1);
        let seq = rt.check_seq;
        rt.checking = Some(port);
        rt.question = None;

        let target = self.hosts.target(host);
        let host_owned = host.to_owned();
        let process = cx.service::<RunnerV1>();
        cx.run(
            async move { check_remote_port(&*process, &target, port).await },
            move |result| Act::PortChecked {
                host: host_owned,
                seq,
                port,
                result,
            },
        );
    }

    pub(crate) fn save_custom_host(&mut self, cx: &mut Cx<Act>) {
        let port = match parse_optional_port(&self.screen.draft_port) {
            Ok(port) => port,
            Err(problem) => {
                self.screen.problem = Some(UiProblem::Host(problem));
                return;
            }
        };
        let draft = CustomHost {
            name: self.screen.draft_name.clone(),
            user: Some(self.screen.draft_user.clone()),
            host: self.screen.draft_host.clone(),
            port,
        };
        match self.hosts.add_custom(&draft) {
            Ok(saved_name) => {
                self.screen.problem = None;
                self.screen.adding = false;
                self.screen.draft_host.clear();
                self.screen.draft_port.clear();
                self.screen.draft_user.clear();
                self.screen.draft_name.clear();
                for key in ["add-host", "add-port", "add-user", "add-name"] {
                    edit_on_surfaces(cx, key, Edit::Clear);
                }
                self.screen.notice = Some(UiNotice::Added(saved_name));
            }
            Err(problem) => {
                self.screen.problem = Some(UiProblem::Host(problem));
            }
        }
    }

    pub(crate) fn remove_custom_host(&mut self, name: &str, cx: &mut Cx<Act>) {
        if self.hosts.remove_custom(name) {
            let _ = self.tunnels.set(name, false, None);
            if let Some(rt) = self.screen.runtime.get_mut(name) {
                rt.check_seq = rt.check_seq.saturating_add(1);
                rt.checking = None;
                rt.question = None;
            }
            self.stop_tunnel(name, cx);
            self.screen.runtime.remove(name);
            self.screen.problem = None;
            self.screen.notice = Some(UiNotice::Removed(name.to_owned()));
        }
    }

    pub(crate) fn handle_port_text(&mut self, host: &str, raw: String, cx: &mut Cx<Act>) {
        let trimmed = raw.trim();
        let saved = self.tunnels.get(host).cloned();
        let was_enabled = saved.as_ref().is_some_and(|item| item.enabled);
        let saved_port = saved.as_ref().map(|item| item.remote_port);

        if trimmed.is_empty() {
            if !was_enabled {
                let _ = self.tunnels.set(host, false, None);
                let rt = self.screen.runtime.entry(host.to_owned()).or_default();
                rt.draft_port = None;
                rt.invalid_port = false;
                rt.question = None;
                self.screen.problem = None;
            } else {
                let rt = self.screen.runtime.entry(host.to_owned()).or_default();
                rt.draft_port = Some(String::new());
                rt.invalid_port = true;
            }
            return;
        }

        match parse_remote_port(trimmed) {
            Err(_) => {
                let rt = self.screen.runtime.entry(host.to_owned()).or_default();
                rt.draft_port = Some(raw);
                rt.invalid_port = true;
            }
            Ok(Some(port)) => {
                {
                    let rt = self.screen.runtime.entry(host.to_owned()).or_default();
                    rt.invalid_port = false;
                    rt.draft_port = Some(port.to_string());
                }
                if was_enabled {
                    if saved_port != Some(port) {
                        self.begin_port_check(host, port, cx);
                    } else if let Some(rt) = self.screen.runtime.get_mut(host) {
                        rt.draft_port = None;
                    }
                } else {
                    match self.tunnels.set(host, false, Some(port)) {
                        Ok(()) => {
                            if let Some(rt) = self.screen.runtime.get_mut(host) {
                                rt.draft_port = None;
                            }
                            self.screen.problem = None;
                        }
                        Err(problem) => {
                            self.screen.problem = Some(UiProblem::Tunnel(problem));
                        }
                    }
                }
            }
            Ok(None) => {}
        }
    }

    pub(crate) fn handle_tunnel_toggle(&mut self, host: &str, on: bool, cx: &mut Cx<Act>) {
        if !on {
            let saved_port = self.tunnels.get(host).map(|item| item.remote_port);
            let _ = self.tunnels.set(host, false, saved_port);
            {
                let rt = self.screen.runtime.entry(host.to_owned()).or_default();
                rt.check_seq = rt.check_seq.saturating_add(1);
                rt.checking = None;
                rt.question = None;
                rt.draft_port = None;
                rt.invalid_port = false;
            }
            let restored = saved_port
                .map(|port| Edit::Set(port.to_string()))
                .unwrap_or(Edit::Clear);
            edit_on_surfaces(cx, &tunnel_port_key(host), restored);
            self.screen.problem = None;
            self.stop_tunnel(host, cx);
            return;
        }

        if self
            .screen
            .runtime
            .get(host)
            .is_some_and(|rt| rt.invalid_port)
        {
            self.screen.problem = Some(UiProblem::Tunnel(TunnelProblem::InvalidRemotePort));
            return;
        }

        let draft = self
            .screen
            .runtime
            .get(host)
            .and_then(|rt| rt.draft_port.clone());
        let port = match draft {
            Some(raw) => match parse_remote_port(&raw) {
                Ok(Some(port)) => Some(port),
                Ok(None) => self.tunnels.get(host).map(|item| item.remote_port),
                Err(problem) => {
                    self.screen.problem = Some(UiProblem::Tunnel(problem));
                    return;
                }
            },
            None => self.tunnels.get(host).map(|item| item.remote_port),
        };

        let Some(port) = port else {
            self.screen.problem = Some(UiProblem::Tunnel(TunnelProblem::NeedPort(host.to_owned())));
            return;
        };
        self.begin_port_check(host, port, cx);
    }

    pub(crate) fn copy_text(&mut self, value: String, cx: &mut Cx<Act>) {
        let clipboard = cx.service::<CopyBoardV1>();
        cx.run(
            async move {
                clipboard
                    .write(
                        Caller::default(),
                        ClipWrite {
                            content: ClipContent::text(value),
                            unrecorded: false,
                        },
                    )
                    .await
            },
            Act::Copied,
        );
    }

    pub(crate) fn write_host_config(&mut self, host: &str, cx: &mut Cx<Act>) {
        let target = self.hosts.target(host);
        let host_owned = host.to_owned();
        let name = host.to_owned();
        let process = cx.service::<RunnerV1>();
        let fs = cx.service::<DiskV1>();
        cx.run(
            async move { resolve_and_write(&*process, &*fs, &name, &target, None).await },
            move |result| Act::ConfigWritten {
                host: host_owned,
                result,
            },
        );
    }
}
