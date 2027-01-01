use fuyu_view::{Broken, Node, check};

use super::{Reply, invalid};

#[cfg(test)]
mod tests;

impl Reply for Node {
    fn checked(parsed: serde_json::Result<Self>) -> Result<Self, String> {
        let tree = parsed.map_err(|error| {
            format!("页面格式无效 / Invalid page at {}:{}", error.line(), error.column())
        })?;
        if matches!(tree, Self::Unknown(_)) {
            return Err("不支持这个页面的根节点 / Unsupported page root node".into());
        }
        check(&tree).map_err(|error| match error {
            Broken::DuplicateId(_) => "页面中有重复的 id / Duplicate id in page".into(),
            other => invalid(other),
        })?;
        Ok(tree)
    }

    fn validate(&self) -> Result<(), String> {
        check(self).map_err(invalid)
    }
}
