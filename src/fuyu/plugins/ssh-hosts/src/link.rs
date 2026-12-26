use fuyu_plugin::api::Caller;
use fuyu_plugin::Cx;
use fuyu_system_base::timer::{After, Cancel, TimerV1};
use fuyu_system_machine::process::{Follow, Keep, Kept, KeptId, Said, Watch as Ending};

use crate::proxy::CLASH_VERGE_PORT;
use crate::services::{DiskV1, RunnerV1};
use crate::ssh_config::resolve_and_write;
use crate::tunnel::{LiveState, STABLE_MS, Story, backoff_ms, ssh_args_with_config};
use crate::{Act, RETRY_PREFIX, SshHosts};

const KEPT_PREFIX: &str = "tunnel:";

fn retry_timer_id(host: &str) -> String {
    format!("{RETRY_PREFIX}{host}")
}

fn kept_id(host: &str) -> String {
    format!("{KEPT_PREFIX}{host}")
}

fn let_go(id: String, cx: &mut Cx<Act>) {
    let process = cx.service::<RunnerV1>();
    cx.send(async move { process.let_go(Caller::default(), KeptId { id }).await.map(drop) });
}

fn cancel_retry(host: &str, cx: &mut Cx<Act>) {
    let id = retry_timer_id(host);
    let timer = cx.service::<TimerV1>();
    cx.send(async move { timer.cancel(Caller::default(), Cancel { id }).await.map(drop) });
}

impl SshHosts {
    fn wants_tunnel(&self, host: &str) -> bool {
        self.tunnels.get(host).is_some_and(|item| item.enabled)
    }

    pub(crate) fn look_at_kept_tunnels(&self, cx: &mut Cx<Act>) {
        let process = cx.service::<RunnerV1>();
        cx.run(
            async move { process.kept(Caller::default(), ()).await.unwrap_or_default() },
            Act::TunnelsKept,
        );
    }

    pub(crate) fn let_go_of_leftovers(&self, kept: Vec<Kept>, cx: &mut Cx<Act>) {
        for Kept { id, .. } in kept {
            let host = id.strip_prefix(KEPT_PREFIX);
            if !host.is_some_and(|host| self.wants_tunnel(host)) {
                let_go(id, cx);
            }
        }
    }

    pub(crate) fn reconcile_tunnels(&mut self, force_port_switch: bool, cx: &mut Cx<Act>) {
        self.sync_proxy_timer(cx);
        let Some(local_port) = self.screen.proxy.map(|found| found.port) else { return };
        let runtime = &self.screen.runtime;
        let needs_launch = |host: &str| {
            runtime.get(host).is_none_or(|rt| {
                rt.state == LiveState::Off
                    || (force_port_switch && rt.local_port != Some(local_port))
            })
        };
        let enabled = self.tunnels.hosts.iter().filter(|entry| entry.enabled);
        let hosts: Vec<String> =
            enabled.map(|entry| entry.host.clone()).filter(|host| needs_launch(host)).collect();
        for host in hosts {
            self.launch_tunnel(&host, cx);
        }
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
        rt.local_port = Some(local_port);
        rt.kept = None;
        if let Some(watch) = rt.listening.take() {
            cx.unwatch(watch);
        }
        cancel_retry(host, cx);

        let target = self.hosts.target(host);
        let config_name = format!("tunnel-{host}");
        let id = kept_id(host);
        let data_dir = cx.data_dir().trim_end_matches('/').to_owned();
        let host = host.to_owned();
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
                let keep = Keep { id, program: "ssh".to_owned(), args, ..Keep::default() };
                let kept = process
                    .keep(Caller::default(), keep)
                    .await
                    .map_err(|failure| format!("Failed to start ssh: {}", failure.message))?;
                let all = Follow { id: kept.id.clone(), run: kept.run, after: 0 };
                let lines = process.lines(Caller::default(), all).await;
                Ok((kept, lines.unwrap_or_default()))
            },
            move |result| Act::TunnelStarted { host, seq, result },
        );
    }

    pub(crate) fn stop_tunnel(&mut self, host: &str, cx: &mut Cx<Act>) {
        if let Some(rt) = self.screen.runtime.get_mut(host) {
            rt.run_seq = rt.run_seq.saturating_add(1);
            rt.state = LiveState::Off;
            rt.local_port = None;
            rt.failures = 0;
            rt.kept = None;
            if let Some(watch) = rt.listening.take() {
                cx.unwatch(watch);
            }
        }
        cancel_retry(host, cx);
        let_go(kept_id(host), cx);
        self.sync_proxy_timer(cx);
    }

    pub(crate) fn tunnel_started(
        &mut self,
        host: &str,
        seq: u64,
        result: Result<(Kept, Vec<Said>), String>,
        cx: &mut Cx<Act>,
    ) {
        if !self.wants_tunnel(host) {
            if result.is_ok() {
                let_go(kept_id(host), cx);
            }
            return;
        }
        let Some(rt) = self.screen.runtime.get_mut(host).filter(|rt| rt.run_seq == seq) else {
            return;
        };
        let (kept, lines) = match result {
            Ok(started) => started,
            Err(reason) => return self.tunnel_ended(host, LiveState::Failed(reason), false, cx),
        };
        rt.kept = Some(kept);
        rt.story = Story::default();
        for said in &lines {
            rt.story.hear(said);
        }
        match lines.last().and_then(|said| said.ended) {
            Some(ended) => self.tunnel_ran_out(host, ended.code, cx),
            None => self.listen_to_tunnel(host, cx),
        }
    }

    fn listen_to_tunnel(&mut self, host: &str, cx: &mut Cx<Act>) {
        let Some(rt) = self.screen.runtime.get_mut(host) else { return };
        let Some(kept) = &rt.kept else { return };
        let (run, pid) = (kept.run, kept.pid);
        let before = if rt.story.up {
            rt.state = LiveState::Connected;
            let host = host.to_owned();
            let ending = Ending { pid, started: None };
            let gone = move |_| Act::TunnelGone { host: host.clone(), run };
            rt.listening.replace(cx.watch(RunnerV1::exit(), ending, gone))
        } else {
            let watch = follow(host, run, rt.story.heard, cx);
            rt.listening.replace(watch)
        };
        if let Some(watch) = before {
            cx.unwatch(watch);
        }
    }

    pub(crate) fn tunnel_said(&mut self, host: &str, run: u64, said: &Said, cx: &mut Cx<Act>) {
        let Some(rt) = self.screen.runtime.get_mut(host) else { return };
        if rt.kept.as_ref().is_none_or(|kept| kept.run != run) || said.seq <= rt.story.heard {
            return;
        }
        let was_up = rt.story.up;
        rt.story.hear(said);
        if let Some(ended) = said.ended {
            self.tunnel_ran_out(host, ended.code, cx);
        } else if rt.story.up && !was_up {
            self.listen_to_tunnel(host, cx);
        }
    }

    pub(crate) fn tunnel_gone(&mut self, host: &str, run: u64, cx: &mut Cx<Act>) {
        let Some(rt) = self.screen.runtime.get_mut(host) else { return };
        if rt.kept.as_ref().is_none_or(|kept| kept.run != run) {
            return;
        }
        let watch = follow(host, run, rt.story.heard, cx);
        if let Some(before) = rt.listening.replace(watch) {
            cx.unwatch(before);
        }
    }

    fn tunnel_ran_out(&mut self, host: &str, code: Option<i32>, cx: &mut Cx<Act>) {
        let Some(rt) = self.screen.runtime.get_mut(host) else { return };
        let started = rt.kept.as_ref().map_or(0, |kept| kept.started_ms);
        let was_stable = rt.story.up && cx.now_ms().saturating_sub(started) >= STABLE_MS;
        let state = rt.story.end(code);
        self.tunnel_ended(host, state, was_stable, cx);
    }

    fn tunnel_ended(&mut self, host: &str, state: LiveState, was_stable: bool, cx: &mut Cx<Act>) {
        let Some(rt) = self.screen.runtime.get_mut(host) else { return };
        if let Some(watch) = rt.listening.take() {
            cx.unwatch(watch);
        }
        rt.kept = None;
        rt.state = state;
        rt.failures = if was_stable { 1 } else { rt.failures.saturating_add(1) };
        let after = After {
            id: retry_timer_id(host),
            millis: backoff_ms(rt.failures),
            notice: None,
        };
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.after(Caller::default(), after).await });
    }
}

fn follow(host: &str, run: u64, after: u64, cx: &mut Cx<Act>) -> fuyu_plugin::Watch {
    let param = Follow { id: kept_id(host), run, after };
    let host = host.to_owned();
    cx.watch(RunnerV1::said(), param, move |said| Act::TunnelSaid {
        host: host.clone(),
        run,
        said,
    })
}
