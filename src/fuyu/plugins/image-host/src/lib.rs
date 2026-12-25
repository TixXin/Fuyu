pub mod model;
pub mod old;
mod page;
pub mod s3;
pub mod services;
pub mod upload;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_input::clipboard::{Content as ClipContent, Write};
use serde::{Deserialize, Serialize};

use crate::model::{
    ACCESS_KEY_ID, CopyFormat, ErrorInfo, FailureReason, HostConfig, LastUpload, SECRET_ACCESS_KEY,
    SavedKeys, clean_bucket, clean_endpoint, clean_key, clean_prefix, clean_public_base,
    clean_region, clip_text,
};
use crate::services::{BlobV1, ClipboardV1, FsV1, IslandV1, LegacyV1, NetV1, SecretsV1, TimerV1};
use crate::upload::{Services, UploadOutcome, UploadSource};

pub const PLUGIN_ID: &str = "@fuyu/image-host";
pub const PAGE: &str = "settings";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub bad: bool,
}

#[derive(Default)]
pub struct Ui {
    pub keys: SavedKeys,
    pub error: Option<ErrorInfo>,
    pub notice: Option<Notice>,
    pub busy: bool,
    pub last_message: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageHost {
    pub config: HostConfig,
    pub last: Option<LastUpload>,
    pub imported: bool,
    #[serde(skip)]
    pub ui: Ui,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Form,
    UploadFile(String),
    UploadBlob(u64),
    #[serde(skip)]
    KeysLoaded(Result<SavedKeys, ErrorInfo>, bool),
    #[serde(skip)]
    Uploaded(Result<UploadOutcome, ErrorInfo>),
    #[serde(skip)]
    Copied(bool, String),
    #[serde(skip)]
    Imported(Result<old::Imported, Failure>),
}

impl ImageHost {
    fn services(cx: &mut Cx<Act>) -> Services {
        Services {
            net: cx.service::<NetV1>(),
            secrets: cx.service::<SecretsV1>(),
            fs: cx.service::<FsV1>(),
            blobs: cx.service::<BlobV1>(),
            clipboard: cx.service::<ClipboardV1>(),
            timer: cx.service::<TimerV1>(),
            island: cx.service::<IslandV1>(),
        }
    }

    fn refresh_keys(&self, clear_secrets_error: bool, cx: &mut Cx<Act>) {
        let secrets = cx.service::<SecretsV1>();
        cx.run(
            async move { upload::load_keys(&*secrets).await },
            move |result| Act::KeysLoaded(result, clear_secrets_error),
        );
    }

    fn start_upload(&mut self, source: UploadSource, copy: bool, open_settings: bool, cx: &mut Cx<Act>) {
        if self.ui.busy {
            return;
        }
        self.ui.busy = true;
        self.ui.error = None;
        self.ui.notice = None;
        let services = Self::services(cx);
        let config = self.config.clone();
        let now_ms = cx.now_ms();
        let local_ms = cx.local_ms();
        cx.run(
            upload::run_upload(services, config, source, now_ms, local_ms, copy, open_settings),
            Act::Uploaded,
        );
    }

    fn copy_last(&mut self, cx: &mut Cx<Act>) {
        let Some(last) = &self.last else { return };
        let url = last.url.clone();
        let text = clip_text(self.config.copy_as, &url);
        let clipboard = cx.service::<ClipboardV1>();
        cx.run(
            async move {
                let write = Write { content: ClipContent::text(text), unrecorded: false };
                clipboard.write(Caller::default(), write).await.is_ok()
            },
            move |ok| Act::Copied(ok, url),
        );
    }

    fn save_secret(&mut self, secret_name: &'static str, raw: &str, cx: &mut Cx<Act>) {
        self.ui.error = None;
        let cleaned = clean_key(raw);
        if cleaned.is_empty() {
            self.ui.notice = Some(Notice { text: cx.t("keys.emptyInput").to_owned(), bad: true });
            return;
        }
        self.ui.notice = None;
        let secrets = cx.service::<SecretsV1>();
        cx.run(
            async move { upload::save_key(&*secrets, secret_name, &cleaned).await },
            |result| Act::KeysLoaded(result, true),
        );
    }

    fn edited(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else { return };
        match row.as_str() {
            "endpoint" => {
                let value: String = cx.value().unwrap_or_default();
                self.config.endpoint = clean_endpoint(&value);
                self.ui.error = None;
                self.ui.notice = None;
            }
            "bucket" => {
                let value: String = cx.value().unwrap_or_default();
                self.config.bucket = clean_bucket(&value);
                self.ui.error = None;
                self.ui.notice = None;
            }
            "region" => {
                let value: String = cx.value().unwrap_or_default();
                self.config.region = clean_region(&value);
                self.ui.error = None;
                self.ui.notice = None;
            }
            "pathStyle" => {
                self.config.path_style = cx.value().unwrap_or(false);
                self.ui.error = None;
                self.ui.notice = None;
            }
            "prefix" => {
                let value: String = cx.value().unwrap_or_default();
                self.config.prefix = clean_prefix(&value);
                self.ui.error = None;
                self.ui.notice = None;
            }
            "publicBase" => {
                let value: String = cx.value().unwrap_or_default();
                self.config.public_base = clean_public_base(&value);
                self.ui.error = None;
                self.ui.notice = None;
            }
            "copyAs" => {
                let value: String = cx.value().unwrap_or_default();
                if let Some(format) = CopyFormat::parse(&value) {
                    self.config.copy_as = format;
                }
                self.ui.error = None;
                self.ui.notice = None;
            }
            "accessKeyId" => {
                let value: String = cx.value().unwrap_or_default();
                self.save_secret(ACCESS_KEY_ID, &value, cx);
            }
            "secretAccessKey" => {
                let value: String = cx.value().unwrap_or_default();
                self.save_secret(SECRET_ACCESS_KEY, &value, cx);
            }
            "clearKeys" => {
                self.ui.error = None;
                self.ui.notice = None;
                let secrets = cx.service::<SecretsV1>();
                cx.run(
                    async move { upload::clear_keys(&*secrets).await },
                    |result| Act::KeysLoaded(result, true),
                );
            }
            "test" => self.start_upload(UploadSource::TestPng, false, false, cx),
            "uploadFile" => {
                let path: String = cx.value().unwrap_or_default();
                if !path.trim().is_empty() {
                    self.start_upload(UploadSource::File(path.replace('\\', "/")), true, true, cx);
                }
            }
            "copyLast" => self.copy_last(cx),
            _ => {}
        }
    }

    fn finish_upload(&mut self, result: Result<UploadOutcome, ErrorInfo>, cx: &mut Cx<Act>) {
        self.ui.busy = false;
        match result {
            Ok(outcome) => {
                self.ui.keys = outcome.keys;
                self.ui.error = None;
                self.last = Some(LastUpload {
                    url: outcome.url.clone(),
                    at: outcome.at_ms,
                    test: outcome.test,
                });
                let message = if outcome.test {
                    None
                } else if outcome.copied {
                    Some(cx.t("result.copied").to_owned())
                } else {
                    Some(cx.tf("result.uploaded", &[("url", &outcome.url)]))
                };
                self.ui.last_message = message.clone();
                self.ui.notice = message.map(|text| Notice { text, bad: false });
            }
            Err(error) => {
                let message = if error.reason == FailureReason::Setup {
                    cx.t("result.notReady").to_owned()
                } else {
                    page::failure_text(&error, cx)
                };
                self.ui.last_message = Some(message);
                self.ui.error = Some(error);
            }
        }
    }

    fn apply_imported(&mut self, imported: old::Imported, cx: &mut Cx<Act>) {
        if let Some(config) = imported.config
            && self.config == HostConfig::default()
        {
            self.config = config;
        }
        if self.last.is_none() {
            self.last = imported.last;
        }
        self.imported = true;
        if imported.adopted_secrets {
            self.refresh_keys(true, cx);
        }
    }
}

impl Plugin for ImageHost {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.refresh_keys(false, cx);
        if !self.imported {
            let legacy = cx.service::<LegacyV1>();
            let fs = cx.service::<FsV1>();
            cx.run(old::fetch(legacy, fs), Act::Imported);
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible && surface.point == Point::Settings {
            let clear = self.ui.error.as_ref().is_some_and(|e| e.reason == FailureReason::Secrets);
            self.refresh_keys(clear, cx);
        }
    }

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::settings(self, env)
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Form => self.edited(cx),
            Act::UploadFile(path) => {
                self.start_upload(UploadSource::File(path.replace('\\', "/")), true, true, cx);
            }
            Act::UploadBlob(id) => self.start_upload(UploadSource::Blob(id), true, true, cx),
            Act::KeysLoaded(result, clear_error) => match result {
                Ok(keys) => {
                    self.ui.keys = keys;
                    if clear_error {
                        self.ui.error = None;
                    }
                }
                Err(error) => self.ui.error = Some(error),
            },
            Act::Uploaded(result) => self.finish_upload(result, cx),
            Act::Copied(ok, url) => {
                self.ui.notice = Some(if ok {
                    Notice { text: cx.t("result.copiedOnly").to_owned(), bad: false }
                } else {
                    Notice { text: cx.tf("result.copyFailed", &[("url", &url)]), bad: true }
                });
            }
            Act::Imported(Ok(imported)) if !self.imported => self.apply_imported(imported, cx),
            Act::Imported(Ok(_)) => {}
            Act::Imported(Err(failure)) => {
                eprintln!("the old image-host config could not be read: {}", failure.code);
            }
        }
    }
}

fuyu_plugin::export!(ImageHost);
