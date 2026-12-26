use std::{path::Path, sync::Weak};

use app_system_net::Net;
use fuyu_api::PluginRuntime;

use super::{Doing, Market, Stuck};
use crate::node::{Failure, NodeRuntime, Phase, Program, State, Usage};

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
        NodeRuntime::configured(data, net, move || {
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

    pub async fn remove_node(&self) -> Result<(), Failure> {
        let result = self.node.as_ref().map_err(Clone::clone)?.remove().await;
        (self.tell)();
        result
    }

    fn node_error(&self, id: &str, why: &Failure) -> Stuck {
        self.now().node_failures.insert(id.to_owned(), why.clone());
        let zh = (self.locale)().starts_with("zh");
        let say = |a: &str, b: &str| if zh { a.to_owned() } else { b.to_owned() };
        let detail = match why {
            Failure::Network(why) => return Stuck::Offline(format!("Node: {why}")),
            Failure::DiskFull => return Stuck::Disk(say(
                "磁盘空间不足。腾出空间后再试。", "Not enough disk space. Free some space and try again.",
            )),
            Failure::Disk(why) => return Stuck::Disk(format!("Node: {why}")),
            Failure::BadPath => return Stuck::Disk(say(
                "Node 目录不可用，请检查后重试。", "The Node folder is unavailable. Check it and try again.",
            )),
            Failure::Unpinned(name) => format!("{name} · {}", say(
                "此版本缺少 Node 包大小或校验值，无法安装。", "The Node size or checksum is missing from this build.",
            )),
            Failure::Unsupported => say("此系统不支持 Node 插件。", "Node plugins are unavailable on this system."),
            Failure::Status(code) => format!("Node HTTP {code} · {}", say("下载失败，请重试。", "Download failed. Try again.")),
            Failure::ArchiveHash | Failure::Program | Failure::Signature | Failure::Archive | Failure::Size | Failure::Range =>
                say("Node 校验失败，请重新下载。", "Node verification failed. Download it again."),
            Failure::Busy => say("Node 正忙，请稍后重试。", "Node is busy. Try again later."),
            _ => format!("{} ({why})", say("Node 准备失败，请重试。", "Could not prepare Node. Try again.")),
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
        let mut progress = node.subscribe();
        let mut prepare = std::pin::pin!(node.prepare());
        let mut last = None;
        loop {
            tokio::select! {
                result = &mut prepare => {
                    result.map_err(|why| self.node_error(id, &why))?;
                    return Ok(());
                }
                changed = progress.changed() => {
                    if changed.is_err() {
                        return Err(self.node_error(id, &Failure::Cancelled));
                    }
                    let state = progress.borrow_and_update().clone();
                    if let State::Downloading(at) = state {
                        let doing = match at.phase {
                            Phase::Waiting => Doing::Waiting,
                            Phase::Download(_) | Phase::Import => Doing::Downloading { have: at.have, all: at.all },
                            Phase::Verify | Phase::Extract => Doing::Installing,
                        };
                        let percent = (at.have * 100 / at.all.max(1), std::mem::discriminant(&doing));
                        if last != Some(percent) {
                            last = Some(percent);
                            self.does(id, doing);
                        }
                    }
                }
            }
        }
    }
}
