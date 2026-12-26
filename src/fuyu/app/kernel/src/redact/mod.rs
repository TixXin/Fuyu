mod paths;
mod secrets;

pub use secrets::redact_sensitive;

pub fn redacted(line: &str, user_home: Option<&str>) -> String {
    let without_secrets = secrets::redact_sensitive(line.trim_end_matches(['\r', '\n']));
    paths::redact_user_paths(&without_secrets, user_home)
}

#[cfg(test)]
mod tests;
