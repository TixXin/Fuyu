use fuyu_plugin::service;
use fuyu_system_base::Content;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileContents {
    pub content: Content,
    pub size: u64,
}

service! {
    pub trait StoreDb as StoreDbV1 = "db/v1" {
        async fn open(Value) -> Value;
        async fn transaction(Value) -> Value;
        stream fn query(Value) -> Value;
    }
}

service! {
    pub trait Disk as DiskV1 = "fs/v1" {
        async fn read(Value) -> FileContents;
        async fn stat(Value) -> Value;
        async fn known_dirs(()) -> Value;
    }
}

service! {
    pub trait TreeScan as TreeScanV1 = "scan/v1" {
        stream fn tree(Value) -> Value;
    }
}

service! {
    pub trait Runner as RunnerV1 = "process/v1" {
        async fn login_env(()) -> Value;
    }
}

service! {
    pub trait Http as HttpV1 = "net/v1" {
        stream fn request(Value) -> Value, within 3600;
    }
}

service! {
    pub trait Before as BeforeV1 = "legacy/v1" {
        async fn home(()) -> Value;
        async fn settings(Value) -> Value;
        async fn adopt_settings(Value) -> Value;
    }
}
