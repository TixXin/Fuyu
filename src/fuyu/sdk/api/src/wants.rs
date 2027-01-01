use serde_json::Value;

use crate::{Manifest, Words};

const MAX_REQUIRES: usize = 8;
const MAX_BETTER: usize = 8;
const MAX_WHY: usize = 60;

/// 清单 `better_with` 的一项：别的插件提供的一个服务，和有了它能多做什么。
#[derive(Debug, Clone, PartialEq)]
pub struct Helper {
    /// 服务名，例如 `"ai/v1"`。
    pub service: String,
    /// 有了它能多做什么，一句话。
    pub why: Words,
}

fn service(name: &str) -> bool {
    name.rsplit_once("/v").is_some_and(|(name, version)| {
        !name.is_empty() && name.len() <= 64 && !version.is_empty() && version.len() <= 3
            && version.bytes().all(|byte| byte.is_ascii_digit())
            && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-.".contains(&byte))
    })
}

impl Manifest {
    fn may_want(&self, name: &str) -> bool {
        service(name) && self.uses.iter().any(|used| used == name) && !self.provides.iter().any(|own| own == name)
    }

    fn listed(&self, key: &str) -> &[Value] {
        self.extra.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
    }

    /// 没有就用不了的服务，由别的插件提供。清单里写 `requires = ["media/v1"]`。
    ///
    /// 写服务名，不写插件名：谁提供都算数。从市场装时，还没有人提供的，浮屿找一个提供它的插件一起装上。
    /// 只写离了它什么都做不成的；少了只是少一项功能的写 [`better_with`](Self::better_with)。
    pub fn requires(&self) -> Vec<&str> {
        let mut found: Vec<&str> = Vec::new();
        for name in self.listed("requires").iter().filter_map(Value::as_str) {
            if found.len() < MAX_REQUIRES && self.may_want(name) && !found.contains(&name) {
                found.push(name);
            }
        }
        found
    }

    /// 有了更好、没有也能用的服务。清单里写
    /// `better_with = [{ service = "ai/v1", zh = "能写总结", en = "Writes summaries" }]`。
    ///
    /// 市场和插件详情里列在「配合使用」下面，用户点一下就能装上提供它的插件。
    pub fn better_with(&self) -> Vec<Helper> {
        let required = self.requires();
        let mut found: Vec<Helper> = Vec::new();
        for item in self.listed("better_with") {
            let word = |key: &str| item.get(key).and_then(Value::as_str).map(str::trim).filter(|word| !word.is_empty() && word.chars().count() <= MAX_WHY);
            let Some(name) = item.get("service").and_then(Value::as_str) else { continue };
            let Some((zh, en)) = word("zh").zip(word("en")) else { continue };
            let is_new = !required.contains(&name) && found.iter().all(|one| one.service != name);
            if found.len() < MAX_BETTER && is_new && self.may_want(name) {
                found.push(Helper { service: name.to_owned(), why: Words { zh: zh.to_owned(), en: en.to_owned() } });
            }
        }
        found
    }

    /// `requires` 和 `better_with` 写得不对的地方。
    pub fn wants_problems(&self) -> Vec<String> {
        let wrong = |key: &str, good: usize| {
            self.extra.get(key).is_some_and(|value| value.as_array().is_none_or(|items| items.len() != good))
        };
        let mut found = Vec::new();
        if wrong("requires", self.requires().len()) {
            found.push(format!(
                "requires 要写 uses 里别的插件提供的服务，不重复，最多 {MAX_REQUIRES} 个 / requires takes up to {MAX_REQUIRES} different services from uses that other plugins provide"
            ));
        }
        if wrong("better_with", self.better_with().len()) {
            found.push(format!(
                "better_with 的每项要有 service（在 uses 里、没写进 requires）和不超过 {MAX_WHY} 个字的 zh、en，最多 {MAX_BETTER} 项 / each better_with needs a service from uses that is not in requires, and zh and en of up to {MAX_WHY} characters; at most {MAX_BETTER}"
            ));
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn manifest(more: Value) -> Manifest {
        let title = json!({"zh": "甲", "en": "One"});
        let mut raw = json!({
            "id": "@demo/one", "version": "1.0.0", "license": "MIT", "title": title, "summary": title, "icon": "i",
            "uses": ["media/v1", "ai/v1", "own/v1"], "provides": ["own/v1"]
        });
        raw.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(raw).unwrap()
    }

    #[test]
    fn a_plugin_says_what_it_cannot_do_without_and_what_helps() {
        let plain = manifest(json!({}));
        assert!(plain.requires().is_empty() && plain.better_with().is_empty() && plain.wants_problems().is_empty());
        let wants = manifest(json!({
            "requires": ["media/v1"], "better_with": [{"service": "ai/v1", "zh": "能总结", "en": "Sums up"}]
        }));
        assert_eq!(wants.requires(), ["media/v1"]);
        assert_eq!(wants.better_with(), [Helper { service: "ai/v1".into(), why: Words { zh: "能总结".into(), en: "Sums up".into() } }]);
        assert!(wants.wants_problems().is_empty());
    }

    #[test]
    fn what_it_cannot_want_is_left_out_and_named() {
        for bad in [json!("media/v1"), json!(["media/v1", "media/v1"]), json!(["@fuyu/music"]), json!(["own/v1"]), json!(["other/v1"])] {
            assert_eq!(manifest(json!({"requires": bad})).wants_problems().len(), 1, "{bad}");
        }
        let long = "长".repeat(MAX_WHY + 1);
        for bad in [json!({"service": "ai/v1", "zh": "能总结"}), json!({"service": "ai/v1", "zh": long, "en": "x"}), json!({"service": "other/v1", "zh": "a", "en": "b"})] {
            let one = manifest(json!({"better_with": [bad]}));
            assert!(one.better_with().is_empty());
            assert_eq!(one.wants_problems().len(), 1);
        }
        let both = manifest(json!({"requires": ["ai/v1"], "better_with": [{"service": "ai/v1", "zh": "a", "en": "b"}]}));
        assert!(both.better_with().is_empty());
        assert_eq!(both.wants_problems().len(), 1);
    }
}
