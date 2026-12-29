use app_kernel::{SwitchError, SwitchOutcome, SwitchStart};
use app_kit::{Lang, Tone};
use gpui::SharedString;

use super::{ResultOfSwitch, say};

type Words = (&'static str, &'static str);

pub(in crate::fresh::plugins) const UNKNOWN: Words = ("开关状态未知", "Switch state unknown");
pub(super) const UNVERIFIED: Words = (
    "无法核对原来的安装。请重新打开插件列表，确认来源和开关状态。",
    "Could not verify the original installation. Reopen Plugins and check the source and switch.",
);

pub(super) fn error(why: SwitchError) -> Words {
    match why {
        SwitchError::NotInstalled => ("插件已卸载，请重新打开插件列表。", "Plugin removed. Reopen Plugins."),
        SwitchError::Conflict => ("插件或开关已变动。请核对来源和当前状态，再决定是否切换。", "The plugin or its switch changed. Check the source and state before switching."),
        SwitchError::Unavailable => ("开关只读。请等插件加载完，或重新打开设置。", "Read only. Wait for plugins to load or reopen Settings."),
        SwitchError::Busy => ("插件正忙，稍后再看开关状态。", "Plugin busy. Check the switch again shortly."),
        SwitchError::Revoked => ("插件已被撤下，无法启用。", "This plugin was withdrawn and cannot be enabled."),
        SwitchError::Paused => ("排查期间暂停运行。请先结束故障排查。", "Paused for troubleshooting. Finish troubleshooting first."),
        SwitchError::UserDisabled => ("你已停用这个插件。要启动它，请先明确启用。", "You turned this plugin off. Enable it to start it."),
        SwitchError::ReadFailed => ("读不到插件，请检查插件文件。", "Could not read the plugin. Check its files."),
        SwitchError::ReleaseFailed => ("上一次运行还没结束，请稍后再试。", "The previous session has not stopped. Try again later."),
        SwitchError::SaveFailed => ("没能保存开关，请检查磁盘空间后再试。", "Could not save the switch. Check disk space and try again."),
        SwitchError::Interrupted => ("操作中断，结果未定。请核对当前开关状态。", "Interrupted. The result is uncertain. Check the current switch state."),
    }
}

pub(super) fn receipt(result: ResultOfSwitch, lang: Lang) -> Option<(SharedString, Tone)> {
    let (words, tone) = match result {
        Ok(SwitchOutcome::Disabled) => return None,
        Ok(SwitchOutcome::Unchanged) => (("开关没有变化。", "The switch was unchanged."), Tone::Dim),
        Ok(SwitchOutcome::DisabledCleanupFailed) => (
            ("已保存停用，但还有资源未释放。请重启浮屿。", "Saved as off. Some resources are still in use. Restart Fuyu."),
            Tone::Warn,
        ),
        Ok(SwitchOutcome::Enabled { start: SwitchStart::Requested, written }) => {
            let words = if written {
                ("已启用，已请求启动。", "Enabled. Start requested.")
            } else {
                ("已请求启动。", "Start requested.")
            };
            (words, Tone::Dim)
        }
        Ok(SwitchOutcome::Enabled { start: SwitchStart::RuntimeBlocked, written }) => {
            let words = if written {
                ("已启用。请先安装 Node。", "Enabled. Install Node to start.")
            } else {
                ("仍缺少 Node，安装后再重试。", "Node is still missing. Install it before retrying.")
            };
            (words, Tone::Warn)
        }
        Ok(SwitchOutcome::Enabled { start: SwitchStart::NotNeeded, .. }) => (
            ("已启用，暂时无需运行。", "Enabled. No need to run right now."),
            Tone::Dim,
        ),
        Ok(SwitchOutcome::Enabled { start: SwitchStart::Unavailable, .. }) => (
            ("已启用，但暂时无法启动。请重启浮屿。", "Enabled, but unable to start. Restart Fuyu."),
            Tone::Warn,
        ),
        Err(why) => (error(why), Tone::Warn),
    };
    Some((say(lang, words), tone))
}
