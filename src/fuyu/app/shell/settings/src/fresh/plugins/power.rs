use std::sync::Arc;

use app_kernel::{SwitchAction, SwitchError, SwitchOutcome, SwitchStart, supports_runtime};
use app_kit::{Lang, Theme};
use gpui::{AppContext, Context, SharedString};

use super::views::say;
use crate::{Act, Word, fresh::{FreshSettings, try_update::TryUpdate}, spec::said};

impl FreshSettings {
    pub(in crate::fresh) fn turn(&mut self, plugin: String, on: bool, cx: &mut Context<Self>) {
        self.apply_switch(plugin, on, false, cx);
    }

    pub(in crate::fresh) fn retry_plugin(&mut self, plugin: String, cx: &mut Context<Self>) {
        self.apply_switch(plugin, true, true, cx);
    }

    fn apply_switch(&mut self, plugin: String, on: bool, retry: bool, cx: &mut Context<Self>) {
        let Some(card) = self.known.facts.card(&plugin) else { return };
        if !supports_runtime(card.runtime) || self.busy.contains_key(&plugin) {
            return;
        }
        let lang = Theme::of(cx).lang;
        let expected = if self.known.switches.available() {
            match self.known.switches.for_card(card) {
                Ok(snapshot) => Some(snapshot.clone()),
                Err(why) => {
                    let title = said(&card.title, lang);
                    self.say_problem_of(&title, Word::NotDone, &switch_error_text(why, lang), cx);
                    self.reload(cx);
                    return;
                }
            }
        } else {
            None
        };
        let action = if retry || (on && expected.as_ref().is_some_and(app_kernel::SwitchSnapshot::can_retry)) {
            SwitchAction::Retry
        } else if on {
            SwitchAction::Enable
        } else {
            SwitchAction::Disable
        };
        self.busy.insert(plugin.clone(), on);
        if matches!(self.at.as_ref(), crate::fresh::pages::PLUGIN_LIST) || self.shelf.splits(self.list_width.now()) {
            self.shelf.held.entry(plugin.clone()).or_insert(!on);
        }
        if crate::fresh::pages::plugin_of(&self.at) == Some(plugin.as_str()) {
            self.forget_topic();
        }
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let id = plugin.clone();
            let done = cx.background_spawn(async move {
                match expected {
                    Some(snapshot) => SwitchDone::Safe(source.apply_plugin_switch(&snapshot, action).await),
                    None => SwitchDone::Legacy(source.act(&id, if on { Act::TurnOn } else { Act::TurnOff }).await),
                }
            }).await;
            let read = this.try_update(cx, |this, cx| {
                this.changes += 1;
                let lang = Theme::of(cx).lang;
                let title = this.known.facts.card(&plugin).map_or_else(|| plugin.clone().into(), |card| said(&card.title, lang));
                match done {
                    SwitchDone::Safe(Ok(outcome)) => {
                        if let Some(warning) = switch_outcome_warning(outcome, lang) {
                            this.say_problem_of(&title, Word::NotDone, &warning, cx);
                        }
                    }
                    SwitchDone::Safe(Err(why)) => {
                        this.say_problem_of(&title, Word::NotDone, &switch_error_text(why, lang), cx);
                    }
                    SwitchDone::Legacy(Ok(())) => {}
                    SwitchDone::Legacy(Err(why)) => {
                        this.say_problem_of(&title, Word::NotDone, &why, cx);
                    }
                }
                this.read(cx)
            });
            if let Some(read) = read {
                read.await;
            }
            this.try_update(cx, |this, cx| {
                this.busy.remove(&plugin);
                cx.notify();
            });
        })
        .detach();
    }
}

enum SwitchDone {
    Safe(Result<SwitchOutcome, SwitchError>),
    Legacy(Result<(), String>),
}

fn switch_error_text(error: SwitchError, lang: Lang) -> SharedString {
    say(lang, match error {
        SwitchError::NotInstalled => ("插件已不在本机，已刷新列表", "This plugin is no longer installed"),
        SwitchError::Conflict => ("插件状态刚变过，请刷新后再试", "This plugin just changed. Refresh and try again"),
        SwitchError::Unavailable => ("现在无法切换这个插件", "This plugin cannot be switched right now"),
        SwitchError::Busy => ("这个插件正在处理中，请稍候", "This plugin is busy. Please wait"),
        SwitchError::Revoked => ("这个插件已被撤下，无法开启", "This plugin has been withdrawn and cannot be enabled"),
        SwitchError::Paused => ("故障排查正在暂停这个插件，请先结束排查", "This plugin is paused by troubleshooting"),
        SwitchError::UserDisabled => ("这个插件已被手动关闭，请先开启", "This plugin is turned off. Enable it first"),
        SwitchError::ReadFailed => ("读取插件信息失败，请检查文件后重试", "Could not read plugin files. Try again"),
        SwitchError::ReleaseFailed => ("停止旧运行状态失败，请稍后重试", "Could not release the previous plugin state"),
        SwitchError::SaveFailed => ("保存插件开关状态失败", "Could not save the plugin switch state"),
        SwitchError::Interrupted => ("操作已中断，请重试", "The operation was interrupted. Try again"),
    })
}

fn switch_outcome_warning(outcome: SwitchOutcome, lang: Lang) -> Option<SharedString> {
    match outcome {
        SwitchOutcome::DisabledCleanupFailed => Some(say(lang, ("已停用，但部分运行资源未正常清理", "Disabled, though some resources did not clean up cleanly"))),
        SwitchOutcome::Enabled { start: SwitchStart::Unavailable, .. } => Some(say(lang, ("已开启，但插件运行通道当前不可用", "Enabled, though the plugin runtime channel is unavailable"))),
        SwitchOutcome::Unchanged | SwitchOutcome::Enabled { .. } | SwitchOutcome::Disabled => None,
    }
}
