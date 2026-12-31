use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use serde_json::Value;

use crate::Manifest;

const MAX_SLOTS: usize = 32;
const MAX_TARGETS: usize = 64;

/// 一条命令想放到哪里。命令只属于写它的插件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub struct ActionTarget<'a> {
    /// 声明位置的插件 ID，形如 @author/plugin。
    pub owner: &'a str,
    /// 位置在该插件内的名字。
    pub name: &'a str,
    /// 只匹配相同的版本。
    pub version: u32,
}

impl<'a> ActionTarget<'a> {
    pub const fn new(owner: &'a str, name: &'a str, version: u32) -> Self {
        Self { owner, name, version }
    }
}

/// 从清单借用的有效条目。原始字段仍在清单和命令的 extra 里。
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct ActionExtensions<'a> {
    /// 本插件声明的位置，每个本地名只声明一个版本。
    pub slots: BTreeMap<&'a str, u32>,
    /// 按本插件的命令 ID 查贡献。同一位置可以有多条命令。
    pub targets: BTreeMap<&'a str, BTreeSet<ActionTarget<'a>>>,
    /// 逐项诊断，包含从零开始的清单下标。
    pub problems: Vec<String>,
}

fn slug(s: &str) -> bool {
    s.len() <= 64
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn owner_part(s: &str) -> bool {
    slug(s)
        && !matches!(s, "con" | "prn" | "aux" | "nul")
        && !(s.len() == 4 && (s.starts_with("com") || s.starts_with("lpt"))
            && s.ends_with(|c: char| c.is_ascii_digit()))
}

pub(crate) fn owner_id(id: &str) -> bool {
    id.strip_prefix('@').and_then(|rest| rest.split_once('/'))
        .is_some_and(|(author, plugin)| owner_part(author) && owner_part(plugin))
}

fn slot(item: &Value) -> Result<(&str, u32), &'static str> {
    if !item.is_object() {
        return Err("需要表 / expected an object");
    }
    if item.get("plugin").is_some() || item.get("command").is_some() {
        return Err("不能指定执行方或命令 / plugin and command are implicit");
    }
    let name = item["name"].as_str().filter(|s| slug(s))
        .ok_or("name 要用小写字母或数字开头，最多 64 位 / expected a lowercase slug in name")?;
    let version = item["version"].as_u64().and_then(|n| u32::try_from(n).ok())
        .filter(|v| *v != 0)
        .ok_or("version 要写正整数 / expected version 1..4294967295")?;
    Ok((name, version))
}

impl<'a> ActionExtensions<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    fn declare(&mut self, item: &'a Value) -> Result<(), &'static str> {
        let (name, version) = slot(item)?;
        if item.get("owner").is_some() {
            return Err("声明只写本地名 / owner is implicit");
        }
        let Entry::Vacant(entry) = self.slots.entry(name) else {
            return Err("位置名重复 / duplicate slot name");
        };
        entry.insert(version);
        Ok(())
    }

    fn contribute(&mut self, id: &'a str, item: &'a Value) -> Result<(), &'static str> {
        let (name, version) = slot(item)?;
        let owner = item["owner"].as_str().filter(|s| owner_id(s))
            .ok_or("owner 要写完整插件 ID / expected owner @author/plugin")?;
        let target = ActionTarget::new(owner, name, version);
        if !self.targets.entry(id).or_default().insert(target) {
            return Err("这条命令重复贡献 / duplicate target for this command");
        }
        Ok(())
    }
}

impl Manifest {
    /// 读取 action_slots 和各条命令的 action_targets。打包时不需要对方在场。
    /// 每个插件最多声明 32 个位置，所有命令合计最多贡献 64 次。超出的条目不参与匹配。
    pub fn action_extensions(&self) -> ActionExtensions<'_> {
        let mut result = ActionExtensions::new();
        if self.extra.contains_key("action_targets") {
            result.problems.push("action_targets 要写在命令里 / expected action_targets on a command".into());
        }
        if let Some(raw) = self.extra.get("action_slots") {
            if let Some(items) = raw.as_array() {
                if items.len() > MAX_SLOTS {
                    result.problems.push(format!("action_slots 最多 {MAX_SLOTS} 项 / too many slots"));
                }
                for (i, item) in items.iter().take(MAX_SLOTS).enumerate() {
                    if let Err(why) = result.declare(item) {
                        result.problems.push(format!("action_slots[{i}]: {why}"));
                    }
                }
            } else {
                result.problems.push("action_slots 需要列表 / expected an array".into());
            }
        }
        let mut remaining = MAX_TARGETS;
        for (i, command) in self.commands.iter().enumerate() {
            if command.extra.contains_key("action_slots") {
                result.problems.push(format!("commands[{i}].action_slots 要写在清单顶层 / expected action_slots at the top level"));
            }
            let Some(raw) = command.extra.get("action_targets") else { continue };
            let path = format!("commands[{i}].action_targets");
            let Some(items) = raw.as_array() else {
                result.problems.push(format!("{path} 需要列表 / expected an array"));
                continue;
            };
            if command.id.is_empty() || command.id.trim() != command.id || command.id.contains(char::is_control) {
                result.problems.push(format!("commands[{i}].id 为空或含无效字符 / invalid command id"));
                continue;
            }
            for (j, item) in items.iter().take(remaining).enumerate() {
                if let Err(why) = result.contribute(&command.id, item) {
                    result.problems.push(format!("{path}[{j}]: {why}"));
                }
            }
            if items.len() > remaining {
                result.problems.push(format!("{path}[{remaining}] 全插件最多 {MAX_TARGETS} 项 / too many targets per plugin"));
                break;
            }
            remaining -= items.len();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn manifest() -> Value {
        let title = json!({"zh": "甲", "en": "One"});
        json!({
            "id": "@demo/one", "version": "1.0.0", "license": "MIT",
            "title": title, "summary": title, "icon": "i",
            "commands": [{"id": "go", "title": title}, {"id": "plain", "title": title}]
        })
    }

    #[test]
    fn older_manifests_need_neither_side_and_unknown_fields_survive() {
        let mut raw = manifest();
        let old: Manifest = serde_json::from_value(raw.clone()).unwrap();
        let empty = old.action_extensions();
        assert!(empty.slots.is_empty() && empty.targets.is_empty() && empty.problems.is_empty());

        raw["commands"][0]["action_targets"] = json!([
            {"owner": "@elsewhere/bar", "name": "toolbar", "version": 1, "future": {"k": 2}}
        ]);
        raw["action_slots"] = json!([{"name": "menu", "version": 2, "more": true}]);
        for runtime in ["rust", "node"] {
            raw["runtime"] = json!(runtime);
            let parsed: Manifest = serde_json::from_value(raw.clone()).unwrap();
            let actions = parsed.action_extensions();
            assert!(actions.problems.is_empty());
            assert_eq!(actions.slots["menu"], 2);
            assert_eq!(actions.targets["go"].first().unwrap().owner, "@elsewhere/bar");
            let written = serde_json::to_value(&parsed).unwrap();
            assert_eq!(written["action_slots"], raw["action_slots"]);
            assert_eq!(written["commands"][0]["action_targets"], raw["commands"][0]["action_targets"]);
        }
    }

    #[test]
    fn bad_entries_do_not_hide_siblings_or_reassign_ownership() {
        let mut raw = manifest();
        raw["action_slots"] = json!([
            {"name": "mine", "version": 1, "owner": "@other/bar"},
            {"name": "toolbar", "version": 1},
            {"name": "toolbar", "version": 2},
            {"name": "a/b", "version": 1},
            {"name": "menu", "version": 0},
            {"name": "menu", "version": 4_294_967_296_u64}
        ]);
        let good = json!({"owner": "@demo/bar", "name": "toolbar", "version": 1});
        raw["commands"][0]["action_targets"] = json!([
            null, good, good, {"owner": "bar", "name": "toolbar", "version": 1},
            {"owner": "@demo/bar", "name": "toolbar", "version": "1"},
            {"owner": "@demo/bar", "name": "toolbar", "version": 1, "command": "plain"}
        ]);
        raw["commands"][1]["action_targets"] = json!({});
        let parsed: Manifest = serde_json::from_value(raw).unwrap();
        let actions = parsed.action_extensions();
        assert_eq!(actions.slots, BTreeMap::from([("toolbar", 1)]));
        assert_eq!(actions.targets["go"].len(), 1);
        assert!(!actions.targets.contains_key("plain"));
        for path in ["action_slots[0]", "action_slots[2]", "action_slots[3]", "action_slots[4]",
            "action_slots[5]", "commands[0].action_targets[0]", "commands[0].action_targets[2]",
            "commands[0].action_targets[3]", "commands[0].action_targets[4]",
            "commands[0].action_targets[5]", "commands[1].action_targets"]
        {
            assert!(actions.problems.iter().any(|line| line.starts_with(path)), "{path}");
        }
        assert_eq!(parsed.commands[1].id, "plain");
    }

    #[test]
    fn target_budget_is_shared_by_all_commands() {
        let mut raw = manifest();
        let items = |n: usize| (0..n).map(|i| json!({"name": format!("place-{i}"), "version": 1})).collect::<Vec<_>>();
        raw["action_slots"] = json!(items(33));
        let mut targets = items(64);
        for target in &mut targets {
            target["owner"] = json!("@demo/bar");
        }
        raw["commands"][0]["action_targets"] = json!(targets);
        raw["commands"][1]["action_targets"] = json!([targets[0]]);
        let parsed: Manifest = serde_json::from_value(raw).unwrap();
        let actions = parsed.action_extensions();
        assert_eq!(actions.slots.len(), 32);
        assert_eq!(actions.targets["go"].len(), 64);
        assert!(!actions.targets.contains_key("plain"));
        assert_eq!(actions.problems.len(), 2);
    }
}
