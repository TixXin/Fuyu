const KEY: &str = "fuyu-settings-focus";

#[derive(Debug, Clone, Copy)]
pub(super) struct Focus<'a> {
    pub(super) section: &'a str,
    pub(super) plugin: Option<&'a str>,
}

fn write(focus: Focus) -> String {
    let key = serde_json::Value::from(KEY);
    let section = serde_json::Value::from(focus.section);
    let plugin = focus.plugin.map(|plugin| format!(", plugin: {}", serde_json::Value::from(plugin))).unwrap_or_default();
    format!("const value = JSON.stringify({{ section: {section}, requestedAt: Date.now(){plugin} }}); localStorage.setItem({key}, value);")
}

pub(super) fn in_open_window(focus: Focus) -> String {
    let key = serde_json::Value::from(KEY);
    let write = write(focus);
    format!(r#"(() => {{ {write} window.dispatchEvent(new StorageEvent("storage", {{ key: {key}, newValue: value }})); }})()"#)
}

pub(super) fn before_first_load(focus: Focus) -> String {
    let key = serde_json::Value::from(KEY);
    let write = write(focus);
    format!("(() => {{ if (sessionStorage.getItem({key})) return; sessionStorage.setItem({key}, \"1\"); {write} }})()")
}

#[cfg(test)]
mod tests {
    use super::{before_first_load, in_open_window, Focus};

    const fn page(section: &str) -> Focus<'_> {
        Focus { section, plugin: None }
    }

    #[test]
    fn an_open_window_is_told_and_a_new_one_reads_the_request_once() {
        let open = in_open_window(page("updates"));
        assert!(open.contains(r#"section: "updates""#) && open.contains(r#"localStorage.setItem("fuyu-settings-focus", value)"#));
        assert!(open.contains("new StorageEvent"));
        let fresh = before_first_load(page("updates"));
        assert!(fresh.contains(r#"sessionStorage.getItem("fuyu-settings-focus")) return"#));
        assert!(!fresh.contains("StorageEvent"));
    }

    #[test]
    fn a_section_name_stays_inside_its_quotes() {
        assert!(in_open_window(page(r#"a" });alert(1)//"#)).contains(r#"section: "a\" });alert(1)//""#));
    }

    #[test]
    fn a_plugin_is_named_next_to_the_page_and_stays_inside_its_quotes() {
        let plugin = |plugin| before_first_load(Focus { section: "pluginsV3", plugin: Some(plugin) });
        assert!(plugin("@fuyu/weather").contains(r#"section: "pluginsV3", requestedAt: Date.now(), plugin: "@fuyu/weather" }"#));
        assert!(plugin(r#"a" });alert(1)//"#).contains(r#"plugin: "a\" });alert(1)//""#));
        assert!(!in_open_window(page("updates")).contains("plugin"));
    }
}
