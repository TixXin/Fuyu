use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// 系统外观。
pub const SERVICE: &str = "appearance/v1";

/// 系统当前给应用的明暗模式。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// 浅色。
    #[default]
    Light,
    /// 深色。
    Dark,
}

/// 同一次读到的系统设置。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Look {
    /// 明暗模式。
    pub theme: Theme,
    /// 强调色，按红、绿、蓝各八位排列。读不到时为空。
    pub accent: Option<u32>,
    /// 用户选择了减少动态。
    pub reduce_motion: bool,
    /// 用户选择了增强对比度。
    pub high_contrast: bool,
    /// 系统地区和语言，例如 zh-CN。
    pub locale: String,
}

service! {
    /// 系统给应用的外观设置。
    pub trait Appearance as AppearanceV1 = "appearance/v1" {
        /// 一次读全。
        async fn current(()) -> Look;
        /// 系统深浅色。
        async fn theme(()) -> Theme;
        /// 系统强调色。
        async fn accent(()) -> Option<u32>;
        /// 系统语言地区。
        async fn locale(()) -> String;
        /// 订阅时先给一份，变化后再给完整的一份。
        state changed -> Look;
    }
}

/// 测试用外观。用 changed 信号模拟变化。
#[derive(Default)]
pub struct FakeAppearance(Mutex<Look>);

impl FakeAppearance {
    /// 设置后续查询的结果。
    pub fn set(&self, look: Look) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = look;
    }
}

impl Appearance for FakeAppearance {
    fn current(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Look, Failure>> {
        Box::pin(async move {
            Ok(self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone())
        })
    }

    fn theme(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Theme, Failure>> {
        Box::pin(async move { Ok(self.current(caller, ()).await?.theme) })
    }

    fn accent(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Option<u32>, Failure>> {
        Box::pin(async move { Ok(self.current(caller, ()).await?.accent) })
    }

    fn locale(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<String, Failure>> {
        Box::pin(async move { Ok(self.current(caller, ()).await?.locale) })
    }
}
