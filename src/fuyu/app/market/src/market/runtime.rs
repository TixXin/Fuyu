use std::{mem::{Discriminant, discriminant}, path::Path, sync::Weak};

use app_system_net::Net;
use fuyu_api::PluginRuntime;

use super::{Doing, Market, Stuck};
use crate::node::{Failure, NodeRuntime, Package, Phase, Program, State, Usage};

#[cfg(test)]
mod tests;
mod wake;

enum Message {
    Pending(Discriminant<Stuck>),
    Paired,
    Separate,
}

pub(super) struct NodeFailure {
    pub(super) why: Failure,
    message: Message,
    recovery: Weak<()>,
}

impl NodeFailure {
    pub(super) fn reported(&mut self, stuck: &Stuck) {
        self.recovery = Weak::new();
        self.message = match self.message {
            Message::Pending(kind) if kind == discriminant(stuck) => Message::Paired,
            _ => Message::Separate,
        };
    }

    pub(super) fn retrying(&self) -> bool {
        self.recovery.strong_count() != 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeCache {
    pub bytes: u64,
    pub installed: usize,
    pub removable: bool,
}

impl Market {
    pub(super) fn nodes(
        market: Weak<Self>,
        data: &Path,
        net: Net,
        local: Option<(&str, &str)>,
    ) -> Result<NodeRuntime, Failure> {
        crate::node::configured(data, net, move || {
            market.upgrade().map_or_else(|| Usage { running: true, ..Usage::default() }, |market| market.node_usage())
        }, local)
    }

    fn node_usage(&self) -> Usage {
        let plugins = self.kernel.plugins();
        let installed = plugins.iter().filter(|one| one.runtime == PluginRuntime::Node).count();
        let running = self.node_running.get().is_some_and(|running| running());
        let installing = !self.now().using_node.is_empty();
        let rollback = installed == 0 && !installing && plugins.iter().any(|one| {
            self.kernel.snapshots(&one.id).iter().any(|old| old.runtime == PluginRuntime::Node)
        });
        Usage { installed, running, installing, rollback, ..Usage::default() }
    }

    pub async fn connect_node(&self, running: impl Fn() -> bool + Send + Sync + 'static) -> Result<(), Failure> {
        let node = self.node.as_ref().map_err(Clone::clone)?;
        self.node_running.set(Box::new(running)).map_err(|_| Failure::Busy)?;
        node.refresh().await
    }

    pub fn node_program(&self) -> Option<Program> {
        self.node.as_ref().ok()?.active()
    }

    pub fn node_package(&self) -> Result<&Package, Failure> {
        self.node.as_ref().map(NodeRuntime::package).map_err(Clone::clone)
    }

    pub fn verify_node(&self, path: &Path) -> Result<Program, Failure> {
        self.node.as_ref().map_err(Clone::clone)?.verify_launch(path)
    }

    pub fn node_status(&self) -> State {
        match &self.node {
            Ok(node) => node.status(),
            Err(why) => State::Broken(why.clone()),
        }
    }

    pub async fn node_cache(&self) -> Result<NodeCache, Failure> {
        let node = self.node.as_ref().map_err(Clone::clone)?;
        let bytes = node.cached_bytes().await?;
        let market = self.me.upgrade().ok_or(Failure::Cancelled)?;
        let usage = tokio::task::spawn_blocking(move || market.node_usage()).await
            .map_err(|error| Failure::Worker(error.to_string()))?;
        let removable = bytes > 0 && usage.installed == 0 && !usage.running
            && !usage.installing && !usage.rollback && !matches!(node.status(), State::Downloading(_));
        Ok(NodeCache { bytes, installed: usage.installed, removable })
    }

    pub async fn prepare_node_now(&self) -> Result<Program, Failure> {
        let node = self.node.as_ref().map_err(Clone::clone)?;
        if self.node_running.get().is_none() {
            return Err(Failure::Worker("Node 宿主未连接 / Node host not connected".into()));
        }
        let result = self.follow_node(node, None, node.prepare()).await;
        (self.tell)();
        if result.is_ok() {
            self.wake_node_plugins().await;
        }
        result
    }

    pub async fn import_node(&self, archive: &Path) -> Result<Program, Failure> {
        let result = self.import_archive(archive).await;
        (self.tell)();
        if result.is_ok() {
            self.wake_node_plugins().await;
        }
        result
    }

    async fn import_archive(&self, archive: &Path) -> Result<Program, Failure> {
        let node = self.node.as_ref().map_err(Clone::clone)?;
        if !self.now().using_node.is_empty() {
            return Err(Failure::Busy);
        }
        let was_ready = node.active().is_some();
        if let Err(why) = self.follow_node(node, None, node.import(archive)).await {
            if why != Failure::Busy && was_ready && node.active().is_none() {
                let _ = node.program().await;
            }
            return Err(why);
        }
        match node.status() {
            State::Ready(active) => Ok(active),
            State::Broken(why) => Err(why),
            _ => node.active().ok_or(Failure::Missing),
        }
    }

    pub async fn remove_node(&self) -> Result<(), Failure> {
        let result = match &self.node {
            Ok(node) => {
                let result = node.remove().await;
                if matches!(&result, Err(why) if *why != Failure::Busy) {
                    let _ = node.program().await;
                }
                result
            }
            Err(why) => Err(why.clone()),
        };
        (self.tell)();
        result
    }

    fn node_error(&self, id: &str, why: &Failure) -> Stuck {
        let stuck = self.node_message(why);
        self.now().node_failures.insert(id.to_owned(), NodeFailure {
            why: why.clone(),
            message: Message::Pending(discriminant(&stuck)),
            recovery: Weak::new(),
        });
        stuck
    }

    fn node_message(&self, why: &Failure) -> Stuck {
        let zh = (self.locale)().starts_with("zh");
        let say = |a: &str, b: &str| if zh { a.to_owned() } else { b.to_owned() };
        let detail = match why {
            Failure::Network(_) => return Stuck::Offline(say(
                "Node 下载失败，请检查网络后重试。", "Could not download Node. Check your connection and try again.",
            )),
            Failure::DiskFull => return Stuck::Disk(say(
                "磁盘空间不足。腾出空间后再试。", "Not enough disk space. Free some space and try again.",
            )),
            Failure::Disk(_) => return Stuck::Disk(say(
                "无法读写 Node 文件，请检查后重试。", "Could not read or write Node files. Check them and try again.",
            )),
            Failure::BadPath => return Stuck::Disk(say(
                "Node 目录不可用，请检查后重试。", "The Node folder is unavailable. Check it and try again.",
            )),
            Failure::Unpinned(_) => say(
                "此版本缺少 Node 包大小或校验值，无法安装。", "The Node size or checksum is missing from this build.",
            ),
            Failure::Unsupported => say("此系统不支持 Node 插件。", "Node plugins are unavailable on this system."),
            Failure::Status(code) if matches!(*code, 408 | 429 | 500..=599) => return Stuck::Offline(
                format!("Node HTTP {code} · {}", say("暂时连不上，请稍后再试。", "Temporarily unavailable. Try again later.")),
            ),
            Failure::Status(code) => format!("Node HTTP {code} · {}", say("下载失败，请重试。", "Download failed. Try again.")),
            Failure::ArchiveHash | Failure::Program | Failure::Signature | Failure::Archive | Failure::Size | Failure::Range =>
                say("Node 校验失败，请重新下载。", "Node verification failed. Download it again."),
            Failure::Busy => say("Node 正忙，请稍后重试。", "Node is busy. Try again later."),
            _ => say("Node 准备失败，请重试。", "Could not prepare Node. Try again."),
        };
        Stuck::Refused(detail)
    }

    pub(super) async fn prepare_node(&self, id: &str) -> Result<(), Stuck> {
        self.now().using_node.insert(id.to_owned());
        let node = self.node.as_ref().map_err(|why| self.node_error(id, why))?;
        if self.node_running.get().is_none() {
            return Err(Stuck::Refused("Node 宿主未连接 / Node host not connected".into()));
        }
        self.does(id, Doing::Waiting);
        let done = self.follow_node(node, Some(id), node.prepare()).await
            .map(drop).map_err(|why| self.node_error(id, &why));
        if done.is_ok() {
            self.now().using_node.remove(id);
            (self.tell)();
        }
        done
    }

    pub(super) async fn wake_node_plugins(&self) {
        wake::recover(self).await;
    }

    pub(super) async fn ensure_node(&self) {
        if self.node_program().is_some() || self.node_running.get().is_none() {
            return;
        }
        let eligible: Vec<_> = self.kernel.plugins().into_iter().filter(|plugin| {
            plugin.runtime == PluginRuntime::Node
                && !matches!(plugin.status, app_kernel::Status::Off { why: Some(_) })
                && !matches!(plugin.source, app_kernel::Source::Developer(_))
                && self.allows_installed(plugin)
        }).collect();
        let needed = eligible.iter().find(|plugin| {
            matches!(&plugin.status, app_kernel::Status::Broken { why } if why == app_kernel::Status::NODE_UNAVAILABLE)
        }).or_else(|| eligible.first());
        let Some(plugin) = needed else { return };
        let Ok(busy) = self.busy(&plugin.id) else { return };
        let prepared = self.prepare_node(&plugin.id).await;
        if let Err(why) = &prepared {
            self.report(&plugin.id, why);
            log::warn!("Node was not prepared for {}: {why}", plugin.id);
        }
        drop(busy);
        if prepared.is_ok() {
            self.wake_node_plugins().await;
        }
    }

    async fn follow_node(
        &self,
        node: &NodeRuntime,
        plugin: Option<&str>,
        work: impl Future<Output = Result<Program, Failure>>,
    ) -> Result<Program, Failure> {
        let mut progress = node.subscribe();
        let mut work = std::pin::pin!(work);
        let mut last = None;
        loop {
            tokio::select! {
                result = &mut work => return result,
                changed = progress.changed() => {
                    if changed.is_err() {
                        return Err(Failure::Cancelled);
                    }
                    let State::Downloading(at) = progress.borrow_and_update().clone() else { continue };
                    let step = (std::mem::discriminant(&at.phase), at.have * 100 / at.all.max(1));
                    if last == Some(step) {
                        continue;
                    }
                    last = Some(step);
                    let Some(id) = plugin else {
                        (self.tell)();
                        continue;
                    };
                    let doing = match at.phase {
                        Phase::Waiting => Doing::Waiting,
                        Phase::Download(_) | Phase::Import => Doing::Downloading { have: at.have, all: at.all },
                        Phase::Verify | Phase::Extract => Doing::Installing,
                    };
                    self.does(id, doing);
                }
            }
        }
    }
}
