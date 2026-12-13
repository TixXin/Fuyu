pub mod background;
pub mod engine;
pub mod host;
mod html;
pub mod otp;

#[cfg(test)]
mod background_tests;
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

pub fn source_on(config: &serde_json::Map<String, serde_json::Value>, source: &str) -> bool {
    matches!(config.get(source), Some(serde_json::Value::Bool(true)))
}
