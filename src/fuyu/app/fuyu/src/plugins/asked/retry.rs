use std::{
    collections::HashMap,
    rc::Weak,
    sync::Arc,
};

use app_kernel::{
    Kernel, Plugin, Status, SwitchAction, SwitchError, SwitchOutcome, SwitchSnapshot, SwitchStart,
};
use app_kit::{Tone, toast::Toast};
use app_shell_ui::{Island, RetryAction, RetryOffer};
use gpui::{AnyWindowHandle, App, Context, SharedString, Window};

use super::Bridge;
use crate::plugins::bridge::Msg;

struct Entry {
    id: u64,
    title: SharedString,
    snapshot: SwitchSnapshot,
}

#[derive(Default)]
pub(in crate::plugins) struct Retries {
    next: u64,
    entries: HashMap<Arc<str>, Entry>,
}

pub(in crate::plugins) struct RetryNotice {
    plugin: String,
    name: SharedString,
    zh: &'static str,
    en: &'static str,
    origin: Option<AnyWindowHandle>,
}

pub(super) struct RetryOrigin {
    pub(super) plugin: String,
    pub(super) name: SharedString,
    pub(super) window: Option<AnyWindowHandle>,
}

impl Retries {
    pub(in crate::plugins) fn sync(&mut self, plugins: &[(Plugin, SwitchSnapshot)], locale: &str) {
        let mut next = HashMap::with_capacity(plugins.len());
        for (plugin, snapshot) in plugins {
            let title: SharedString = plugin
                .manifest
                .as_ref()
                .map(|manifest| manifest.title.get(locale))
                .filter(|title| !title.is_empty())
                .unwrap_or(&plugin.id)
                .to_owned()
                .into();
            let id = match self.entries.get(&plugin.id) {
                Some(old) if old.snapshot == *snapshot => old.id,
                _ => {
                    self.next = self.next.wrapping_add(1);
                    self.next
                }
            };
            next.insert(
                Arc::clone(&plugin.id),
                Entry {
                    id,
                    title,
                    snapshot: snapshot.clone(),
                },
            );
        }
        self.entries = next;
    }

    pub(super) fn current_title(&self, plugin: &str) -> Option<SharedString> {
        self.entries.get(plugin).map(|entry| entry.title.clone())
    }

    pub(super) fn title(&self, plugin: &str) -> SharedString {
        self.current_title(plugin)
            .unwrap_or_else(|| SharedString::from(plugin.to_owned()))
    }

    pub(super) fn offer(&self, bridge: &Weak<Bridge>, plugin: &str) -> RetryOffer {
        let Some(entry) = self.entries.get(plugin) else {
            return RetryOffer::Unavailable;
        };
        if !entry.snapshot.can_retry() {
            return RetryOffer::Unavailable;
        }
        let bridge = bridge.clone();
        let target = entry.snapshot.clone();
        let name = entry.title.clone();
        RetryOffer::Ready(RetryAction::new(entry.id, move |window, cx| {
            if let Some(bridge) = bridge.upgrade() {
                bridge.retry_switch(target.clone(), name.clone(), Some(window.window_handle()), cx);
            }
        }))
    }
}

impl Bridge {
    pub(in crate::plugins) fn retry_offer(&self, plugin: &str) -> RetryOffer {
        self.retries.borrow().offer(&self.me, plugin)
    }

    pub(super) fn retry_switch(
        &self,
        target: SwitchSnapshot,
        name: SharedString,
        window: Option<AnyWindowHandle>,
        cx: &mut App,
    ) {
        let Some(kernel) = self.kernel() else { return };
        let plugin = target.id().to_owned();
        let Some(request) = Self::prepare_retry_switch(Arc::clone(&kernel), target) else { return };
        let origin = RetryOrigin { plugin, name, window };
        self.submit_retry_for(kernel, origin, request, cx);
    }

    pub(super) fn submit_retry_for(
        &self,
        kernel: Arc<Kernel>,
        origin: RetryOrigin,
        request: impl Future<Output = Result<SwitchOutcome, SwitchError>> + Send + 'static,
        cx: &mut App,
    ) {
        let inbox = self.inbox.clone();
        cx.background_executor()
            .spawn(async move {
                let result = request.await;
                report(&origin.plugin, &result);
                if let Some(notice) = failure_notice(&kernel, origin, &result) {
                    drop(inbox.unbounded_send(Msg::RetryFailed(notice)));
                }
            })
            .detach();
    }

    pub(in crate::plugins) fn show_retry_notice(
        &self,
        notice: RetryNotice,
        island: &mut Island,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) {
        let chinese = self.chinese.get();
        let reason = if chinese { notice.zh } else { notice.en };
        let name = self
            .retries
            .borrow()
            .current_title(&notice.plugin)
            .unwrap_or(notice.name);
        let label = if name.is_empty() {
            notice.plugin.as_str()
        } else {
            name.as_ref()
        };
        let words = if chinese {
            format!("{label}：{reason}")
        } else {
            format!("{label}: {reason}")
        };
        let toast = Toast::new(format!("retry-{}", notice.plugin), words)
            .tone(Tone::Warn)
            .icon("triangle-alert");
        if notice.origin.is_some_and(|from| {
            from != window.window_handle()
                && self.wings.shows_drawer_in(from, cx)
                && toast.clone().show_over(from, cx)
        }) {
            return;
        }
        island.say(toast, window, cx);
    }

    pub(super) fn prepare_retry(
        &self,
        plugin: &str,
    ) -> Option<impl Future<Output = Result<SwitchOutcome, SwitchError>> + use<>> {
        let kernel = self.kernel()?;
        let Some((_, target)) = kernel.plugins_with_switches().into_iter()
            .find(|(entry, _)| &*entry.id == plugin)
        else {
            log::debug!("plugins: retry skipped for missing plugin {plugin}");
            return None;
        };
        Self::prepare_retry_switch(kernel, target)
    }

    pub(in crate::plugins) fn prepare_retry_switch(
        kernel: Arc<Kernel>,
        target: SwitchSnapshot,
    ) -> Option<impl Future<Output = Result<SwitchOutcome, SwitchError>> + use<>> {
        if !target.can_retry() {
            log::debug!("plugins: {} is not eligible for retry", target.id());
            return None;
        }
        Some(async move { kernel.apply_plugin_switch(&target, SwitchAction::Retry).await })
    }
}

fn failure_words(
    kernel: &Kernel,
    plugin: &str,
    result: &Result<SwitchOutcome, SwitchError>,
) -> Option<(&'static str, &'static str)> {
    match result {
        Ok(SwitchOutcome::Unchanged)
        | Ok(SwitchOutcome::Enabled {
            start: SwitchStart::Requested | SwitchStart::NotNeeded,
            ..
        }) => None,
        Ok(SwitchOutcome::Enabled {
            start: SwitchStart::RuntimeBlocked,
            ..
        }) => Some((
            "仍缺少 Node，安装后再重试",
            "Node is still missing. Install it before retrying.",
        )),
        Ok(SwitchOutcome::Enabled {
            start: SwitchStart::Unavailable,
            ..
        }) => Some((
            "暂时无法启动，请重启浮屿",
            "Unable to start right now. Restart Fuyu.",
        )),
        Ok(SwitchOutcome::Disabled | SwitchOutcome::DisabledCleanupFailed) => Some((
            "插件已停用，请到设置里重新启用",
            "Plugin is off. Enable it in Settings.",
        )),
        Err(SwitchError::Conflict) => {
            if matches!(
                kernel.status(plugin),
                Some(
                    Status::Starting
                        | Status::Running
                        | Status::Idle
                        | Status::NotNeeded
                        | Status::Waiting { .. }
                        | Status::Updating
                )
            ) {
                None
            } else {
                Some(("插件状态已变动，请重试", "Plugin state changed. Try again."))
            }
        }
        Err(SwitchError::Busy) => Some(("插件正忙，请稍后再试", "Plugin is busy. Try again shortly.")),
        Err(SwitchError::ReleaseFailed) => Some((
            "上一次运行还没结束，请稍后再试",
            "Previous session has not stopped. Try again later.",
        )),
        Err(SwitchError::SaveFailed) => Some((
            "没能保存开关，请检查磁盘空间后再试",
            "Could not save the switch. Check disk space and try again.",
        )),
        Err(SwitchError::ReadFailed) => Some((
            "读不到插件，请检查插件文件",
            "Could not read the plugin. Check its files.",
        )),
        Err(SwitchError::Interrupted) => Some((
            "操作中断，请查看插件当前状态",
            "Operation interrupted. Check the plugin state.",
        )),
        Err(SwitchError::Unavailable) => Some((
            "暂时无法启动，请稍后再试",
            "Unable to start right now. Try again later.",
        )),
        Err(SwitchError::UserDisabled) => Some((
            "你已停用这个插件，请到设置里启用",
            "This plugin is turned off. Enable it in Settings.",
        )),
        Err(SwitchError::Paused) => Some((
            "排查期间暂停运行，请先结束故障排查",
            "Paused for troubleshooting. Finish troubleshooting first.",
        )),
        Err(SwitchError::Revoked) => Some((
            "插件已被撤下，无法启用",
            "This plugin was withdrawn and cannot be enabled.",
        )),
        Err(SwitchError::NotInstalled) => Some(("插件已卸载", "Plugin was removed.")),
    }
}

fn failure_notice(
    kernel: &Kernel,
    origin: RetryOrigin,
    result: &Result<SwitchOutcome, SwitchError>,
) -> Option<RetryNotice> {
    let (zh, en) = failure_words(kernel, &origin.plugin, result)?;
    Some(RetryNotice {
        plugin: origin.plugin,
        name: origin.name,
        zh,
        en,
        origin: origin.window,
    })
}

pub(super) fn report(plugin: &str, result: &Result<SwitchOutcome, SwitchError>) {
    match result {
        Ok(SwitchOutcome::Unchanged) => log::debug!("plugins: retry left {plugin} unchanged"),
        Ok(SwitchOutcome::Enabled { start, .. }) => match start {
            SwitchStart::Requested => log::debug!("plugins: requested a start for {plugin}"),
            SwitchStart::RuntimeBlocked => log::warn!("plugins: runtime missing for {plugin}"),
            SwitchStart::NotNeeded => log::debug!("plugins: start conditions unmet for {plugin}"),
            SwitchStart::Unavailable => log::warn!("plugins: start channel unavailable for {plugin}"),
        },
        Ok(SwitchOutcome::Disabled) => log::warn!("plugins: unexpected disable on retry for {plugin}"),
        Ok(SwitchOutcome::DisabledCleanupFailed) => {
            log::warn!("plugins: {plugin} disabled with cleanup pending on retry");
        }
        Err(SwitchError::Busy) => log::debug!("plugins: retry skipped while {plugin} is busy"),
        Err(why @ (SwitchError::Conflict | SwitchError::NotInstalled | SwitchError::UserDisabled
            | SwitchError::Paused | SwitchError::Revoked)) => {
            log::debug!("plugins: retry no longer applies to {plugin}: {why:?}");
        }
        Err(why) => log::warn!("plugins: retry failed for {plugin}: {why:?}"),
    }
}
