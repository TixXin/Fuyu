use serde_json::Value;

use crate::{Manifest, extensions::owner_id};

const MAX_PARTS: usize = 32;

impl Manifest {
    /// 这个插件是谁的子插件。清单里写 `part_of = "@fuyu/agents"`。
    ///
    /// 子插件在设置和市场里列在主插件下面，主插件没装或关着时不启动。谁都能给别人的插件写子插件，
    /// 主插件不用先登记。只有一层：主插件自己不能再是别人的子插件。写得不对时当没写。
    pub fn part_of(&self) -> Option<&str> {
        let head = self.extra.get("part_of")?.as_str()?;
        (owner_id(head) && head != self.id).then_some(head)
    }

    /// 插件有自己的配色。清单里写 `own_look = true`，设置里就会给用户一个换回浮屿配色的开关。
    pub fn has_own_look(&self) -> bool {
        self.extra.get("own_look").and_then(Value::as_bool).unwrap_or_default()
    }

    /// 装这个插件时一起装的子插件。清单里写 `parts = ["@fuyu/agent-claude"]`。
    ///
    /// 写在这里的才能随主插件一起装。别人写的子插件由用户自己到市场里挑。
    pub fn parts(&self) -> Vec<&str> {
        let listed = self.extra.get("parts").and_then(Value::as_array);
        let mut parts: Vec<&str> = Vec::new();
        for part in listed.into_iter().flatten().filter_map(Value::as_str) {
            if parts.len() < MAX_PARTS && owner_id(part) && part != self.id && !parts.contains(&part) {
                parts.push(part);
            }
        }
        parts
    }

    /// `part_of` 和 `parts` 写得不对的地方。
    pub fn family_problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        if self.extra.contains_key("part_of") && self.part_of().is_none() {
            found.push("part_of 要写主插件的完整 ID，不能是自己 / part_of takes the id of another plugin, @author/plugin".to_owned());
        }
        let Some(parts) = self.extra.get("parts") else { return found };
        if parts.as_array().is_none_or(|parts| parts.len() != self.parts().len()) {
            found.push(format!(
                "parts 要写子插件的完整 ID，不重复，最多 {MAX_PARTS} 个 / parts takes up to {MAX_PARTS} different plugin ids, @author/plugin"
            ));
        }
        if self.part_of().is_some() {
            found.push("子插件不能再带子插件 / a plugin with part_of cannot have parts".to_owned());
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
            "id": "@demo/one", "version": "1.0.0", "license": "MIT",
            "title": title, "summary": title, "icon": "i"
        });
        raw.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(raw).unwrap()
    }

    #[test]
    fn a_plugin_names_its_head_or_its_parts() {
        let alone = manifest(json!({}));
        assert!(alone.part_of().is_none() && alone.parts().is_empty() && alone.family_problems().is_empty());
        let part = manifest(json!({"part_of": "@else/head"}));
        assert_eq!(part.part_of(), Some("@else/head"));
        assert!(part.family_problems().is_empty());
        assert_eq!(serde_json::to_value(&part).unwrap()["part_of"], "@else/head");
        let head = manifest(json!({"parts": ["@demo/two", "@else/three"]}));
        assert_eq!(head.parts(), ["@demo/two", "@else/three"]);
        assert!(head.family_problems().is_empty());
    }

    #[test]
    fn what_is_written_wrong_counts_as_not_written() {
        for bad in [json!("head"), json!("@demo/one"), json!(["@a/b"]), json!("")] {
            let part = manifest(json!({"part_of": bad}));
            assert_eq!(part.part_of(), None);
            assert_eq!(part.family_problems().len(), 1);
        }
        let head = manifest(json!({"parts": ["@demo/two", "@demo/two", "@demo/one", 4]}));
        assert_eq!(head.parts(), ["@demo/two"]);
        assert_eq!(head.family_problems().len(), 1);
        let both = manifest(json!({"part_of": "@a/b", "parts": ["@c/d"]}));
        assert_eq!(both.family_problems().len(), 1);
    }
}
