use std::sync::Arc;

use fuyu_plugin::api::{Caller, service};
use serde_json::{Value, json};

pub const TURN_BYTES: usize = 128 << 10;
const LONGEST_RETRY_MS: u64 = 300_000;

pub fn retry_after(failures: u32) -> u64 {
    let doubled = failures.saturating_sub(1).min(16);
    (5_000_u64 << doubled).min(LONGEST_RETRY_MS)
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(Value) -> Value;
        async fn write(Value) -> ();
        async fn append(Value) -> ();
        async fn list(Value) -> Value;
        async fn create_dir(Value) -> ();
        async fn rename(Value) -> ();
        async fn remove(Value) -> ();
        async fn known_dirs(()) -> Value;
    }
}

service! {
    pub trait Archive as ArchiveV1 = "archive/v1" {
        stream fn create(Value) -> Value, within 900;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn at(Value) -> ();
        async fn after(Value) -> ();
        async fn cancel(Value) -> bool;
        async fn wait(Value) -> (), within 3600;
        event due -> Value;
        event clock -> Value;
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn reveal(Value) -> ();
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> Value;
        async fn settings(Value) -> Value;
    }
}

service! {
    pub trait Commands as CommandsV1 = "commands/v1" {
        async fn list(()) -> Value;
        async fn plugins(()) -> Value;
        event changed -> ();
    }
}

service! {
    pub trait Backups as BackupsV1 = "backup/v1" {
        async fn list(()) -> Value;
        async fn make(()) -> Value, within 900;
        async fn restore(Value) -> bool, within 3600;
        event changed -> ();
    }
}

service! {
    pub trait Secrets as SecretsV1 = "secrets/v1" {
        async fn list(Value) -> Value;
    }
}

pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for byte in input.bytes() {
        if byte == b'=' || byte.is_ascii_whitespace() {
            continue;
        }
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

pub fn fs_read_req(path: &str, offset: u64, length: u64) -> Value {
    json!({ "path": path, "offset": offset, "length": length, "blob": false })
}

pub fn fs_write_req(path: &str, text: &str) -> Value {
    json!({ "path": path, "content": { "text": text } })
}

pub fn fs_rename_req(from: &str, to: &str, replace: bool) -> Value {
    json!({ "from": from, "to": to, "replace": replace })
}

pub fn fs_at_req(path: &str) -> Value {
    json!({ "path": path })
}

pub fn fs_remove_req(path: &str) -> Value {
    json!({ "path": path, "recursive": false, "permanent": false })
}

pub fn timer_at_req(id: &str, at_ms: i64) -> Value {
    json!({ "id": id, "atMs": at_ms })
}

pub fn timer_after_req(id: &str, millis: u64) -> Value {
    json!({ "id": id, "millis": millis })
}

pub fn timer_cancel_req(id: &str) -> Value {
    json!({ "id": id })
}

pub fn timer_wait_req(millis: u64) -> Value {
    json!({ "millis": millis })
}

pub fn secrets_list_req(plugin: &str) -> Value {
    json!({ "plugin": plugin })
}

pub struct Pacer {
    timer: Arc<dyn Timer>,
    spent: usize,
}

impl Pacer {
    pub fn new(timer: Arc<dyn Timer>) -> Self {
        Self { timer, spent: 0 }
    }

    pub async fn spend(&mut self, bytes: usize) {
        self.spent += bytes;
        if self.spent >= TURN_BYTES {
            self.rest().await;
        }
    }

    pub async fn rest(&mut self) {
        self.spent = 0;
        if let Err(failure) = self.timer.wait(Caller::default(), timer_wait_req(0)).await {
            eprintln!("backup pace wait failed: {}", failure.code);
        }
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

    fn part_of<Slim: Contract, Whole: Contract>() {
        assert_eq!(Slim::NAME, Whole::NAME);
        for method in Slim::METHODS {
            assert!(Whole::METHODS.contains(method), "{} has no method {method}", Whole::NAME);
            let waits = |all: &[(&str, u32)]| all.iter().find(|(name, _)| name == method).map(|(_, secs)| *secs);
            assert_eq!(waits(Slim::WITHIN), waits(Whole::WITHIN), "{} {method}", Whole::NAME);
        }
        for event in Slim::EVENTS {
            assert!(Whole::EVENTS.contains(event), "{} has no event {event}", Whole::NAME);
        }
    }

    #[test]
    fn every_slim_service_matches_sdk_contract_and_wire_types() {
        part_of::<super::FsV1, fuyu_system_data::fs::FsV1>();
        part_of::<super::ArchiveV1, fuyu_system_data::archive::ArchiveV1>();
        part_of::<super::TimerV1, fuyu_system_base::timer::TimerV1>();
        part_of::<super::ShellIntegrationV1, fuyu_system_integration::shell::ShellIntegrationV1>();
        part_of::<super::LegacyV1, fuyu_system_legacy::LegacyV1>();
        part_of::<super::CommandsV1, fuyu_contracts_plugins::commands::CommandsV1>();
        part_of::<super::SecretsV1, fuyu_system_machine::secrets::SecretsV1>();

        let sdk_put: fuyu_system_data::fs::Put = serde_json::from_value(super::fs_write_req("a.json", "hi")).unwrap();
        assert_eq!(sdk_put.path, "a.json");
        let sdk_rename: fuyu_system_data::fs::Rename =
            serde_json::from_value(super::fs_rename_req("a.tmp", "a.json", true)).unwrap();
        assert!(sdk_rename.replace);
        let sdk_read: fuyu_system_data::fs::Read = serde_json::from_value(super::fs_read_req("a.json", 0, 64)).unwrap();
        assert_eq!(sdk_read.length, Some(64));
        let sdk_at: fuyu_system_base::timer::At = serde_json::from_value(super::timer_at_req("x", 42)).unwrap();
        assert_eq!(sdk_at.at_ms, 42);
        let sdk_after: fuyu_system_base::timer::After =
            serde_json::from_value(super::timer_after_req("x", 5000)).unwrap();
        assert_eq!(sdk_after.millis, 5000);
        let sdk_sec: fuyu_system_machine::secrets::List =
            serde_json::from_value(super::secrets_list_req("@fuyu/weather")).unwrap();
        assert_eq!(sdk_sec.plugin.as_deref(), Some("@fuyu/weather"));
        assert_eq!(super::decode_base64("aGVsbG8=").unwrap(), b"hello");
    }
}
