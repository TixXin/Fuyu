use fuyu_contracts_ai::codes;

use crate::address::Address;

pub const CUSTOM: &str = "custom";
pub const NEW_INSTALL: &str = "siliconflow";
pub const FALLBACK: &str = "deepseek";
pub const MAX_MODEL: usize = 200;

#[derive(Debug, PartialEq, Eq)]
pub struct Provider {
    pub id: &'static str,
    base: Option<&'static str>,
    pub model: Option<&'static str>,
}

pub const PROVIDERS: [Provider; 7] = [
    Provider { id: "deepseek", base: Some("https://api.deepseek.com"), model: Some("deepseek-flash") },
    Provider { id: "volcengine", base: Some("https://ark.cn-beijing.volces.com/api/v3"), model: None },
    Provider { id: "dashscope", base: Some("https://dashscope.aliyuncs.com/compatible-mode/v1"), model: None },
    Provider { id: "moonshot", base: Some("https://api.moonshot.cn/v1"), model: None },
    Provider { id: "siliconflow", base: Some("https://api.siliconflow.cn/v1"), model: None },
    Provider { id: "openai", base: Some("https://api.openai.com/v1"), model: None },
    Provider { id: CUSTOM, base: None, model: None },
];

pub fn find(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

pub fn is_engine_id(id: &str) -> bool {
    let mut letters = id.bytes();
    id.len() <= fuyu_contracts_ai::engines::MAX_ID
        && letters.next().is_some_and(|first| first.is_ascii_lowercase())
        && letters.all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || matches!(letter, b'.' | b'_' | b'-'))
}

impl Provider {
    pub fn is_custom(&self) -> bool {
        self.base.is_none()
    }

    pub fn address(&self, custom: &str) -> Result<Address, &'static str> {
        match self.base {
            Some(base) => Address::custom(base),
            None if custom.trim().is_empty() => Err(codes::NO_ADDRESS),
            None => Address::custom(custom),
        }
    }

    pub fn model(&self, named: Option<&str>) -> Result<String, &'static str> {
        let named = named.map(str::trim).filter(|model| !model.is_empty());
        match named.or(self.model) {
            Some(model) if model.chars().count() <= MAX_MODEL => Ok(model.to_owned()),
            Some(_) => Err(codes::MODEL_LONG),
            None => Err(codes::NO_MODEL),
        }
    }
}
