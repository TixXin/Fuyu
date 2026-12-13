pub mod engine;
mod html;
pub mod otp;

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod otp_tests;

pub const PLUGIN_ID: &str = "messages";
pub const QQ: &str = "qq";
pub const WECHAT: &str = "wechat";
pub const MAIL: &str = "mail";
pub const TELEGRAM: &str = "telegram";
pub const DISCORD: &str = "discord";
pub const WHATSAPP: &str = "whatsapp";
pub const TIM: &str = "tim";
pub const FEISHU: &str = "feishu";
pub const DINGTALK: &str = "dingtalk";
pub const WECOM: &str = "wecom";
pub const LINE: &str = "line";
