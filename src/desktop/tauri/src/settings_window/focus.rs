const KEY: &str = "fuyu-settings-focus";

fn write(section: &str) -> String {
    let key = serde_json::Value::from(KEY);
    let section = serde_json::Value::from(section);
    format!("const value = JSON.stringify({{ section: {section}, requestedAt: Date.now() }}); localStorage.setItem({key}, value);")
}

pub(super) fn in_open_window(section: &str) -> String {
    let key = serde_json::Value::from(KEY);
    let write = write(section);
    format!(r#"(() => {{ {write} window.dispatchEvent(new StorageEvent("storage", {{ key: {key}, newValue: value }})); }})()"#)
}

pub(super) fn before_first_load(section: &str) -> String {
    let key = serde_json::Value::from(KEY);
    let write = write(section);
    format!("(() => {{ if (sessionStorage.getItem({key})) return; sessionStorage.setItem({key}, \"1\"); {write} }})()")
}

#[cfg(test)]
mod tests {
    use super::{before_first_load, in_open_window};

    #[test]
    fn an_open_window_is_told_and_a_new_one_reads_the_request_once() {
        let open = in_open_window("updates");
        assert!(open.contains(r#"section: "updates""#) && open.contains(r#"localStorage.setItem("fuyu-settings-focus", value)"#));
        assert!(open.contains("new StorageEvent"));
        let fresh = before_first_load("updates");
        assert!(fresh.contains(r#"sessionStorage.getItem("fuyu-settings-focus")) return"#));
        assert!(!fresh.contains("StorageEvent"));
    }

    #[test]
    fn a_section_name_stays_inside_its_quotes() {
        assert!(in_open_window(r#"a" });alert(1)//"#).contains(r#"section: "a\" });alert(1)//""#));
    }
}
