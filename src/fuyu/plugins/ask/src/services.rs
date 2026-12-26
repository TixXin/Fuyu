use fuyu_contracts_island::{Hold, Open as IslandOpen, Settings};
use fuyu_contracts_planner::notes::Write as NoteWrite;
use fuyu_plugin::api::service;
use fuyu_system_base::Bytes;
use fuyu_system_base::blob::{Id as BlobId, Lend, Read as BlobRead};
use fuyu_system_capture::pick::{Finish, Opened};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format as ImageFormat, Output, Probe, Resize};
use fuyu_system_image::ocr::{Look, Recognized};
use fuyu_system_input::clipboard::{Data, Read as ClipRead};
use fuyu_system_legacy::{Settings as LegacySettings, Wanted};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ignored {}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TodoItem {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClipCurrent {
    pub private: bool,
    pub text: Option<Data>,
    pub image: Option<Data>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClipTextWrite {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Data>,
    pub unrecorded: bool,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImageDims {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResizeStep {
    Resize(Resize),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JpegRun {
    pub source: Source,
    #[serde(default)]
    pub steps: Vec<ResizeStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<ImageFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<u8>,
    #[serde(default)]
    pub output: Output,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MadeBlob {
    pub blob: Option<u64>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuickPickOpen {
    pub quick: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PickedShot {
    pub blob: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PickedWhat {
    Done(PickedShot),
    Button {
        #[serde(default)]
        button: String,
        shot: PickedShot,
    },
    Color {
        #[serde(default)]
        color: String,
    },
    Hints {
        #[serde(default)]
        shown: bool,
    },
    Styled {
        #[serde(default)]
        style: Ignored,
    },
    Cancelled,
    Failed {
        #[serde(default)]
        reason: String,
        #[serde(default)]
        open: bool,
    },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlimPicked {
    pub session: u64,
    pub what: PickedWhat,
}

service! {
    pub trait AskIsland as AskIslandV1 = "island/v1" {
        async fn open(IslandOpen) -> ();
        async fn close(()) -> ();
        async fn settings(Settings) -> ();
        async fn hold(Hold) -> ();
    }
}

service! {
    pub trait AskTodos as AskTodosV1 = "todos/v1" {
        async fn add(TodoItem) -> Ignored;
    }
}

service! {
    pub trait AskNotes as AskNotesV1 = "notes/v1" {
        async fn set(NoteWrite) -> Ignored;
    }
}

service! {
    pub trait AskClipboard as AskClipboardV1 = "clipboard/v1" {
        async fn read(ClipRead) -> ClipCurrent;
        async fn write(ClipTextWrite) -> ();
    }
}

service! {
    pub trait AskBlob as AskBlobV1 = "blob/v1" {
        async fn read(BlobRead) -> Bytes;
        async fn size(BlobId) -> u64;
        async fn release(BlobId) -> bool;
        async fn lend(Lend) -> ();
    }
}

service! {
    pub trait AskImage as AskImageV1 = "image/v1" {
        async fn info(Probe) -> ImageDims;
        async fn run(JpegRun) -> MadeBlob;
    }
}

service! {
    pub trait AskOcr as AskOcrV1 = "ocr/v1" {
        async fn recognize(Look) -> Recognized;
    }
}

service! {
    pub trait AskScreenPick as AskScreenPickV1 = "screen-pick/v1" {
        async fn open(QuickPickOpen) -> Opened;
        async fn finish(Finish) -> ();
        event picked -> SlimPicked;
    }
}

service! {
    pub trait AskLegacy as AskLegacyV1 = "legacy/v1" {
        async fn settings(Wanted) -> LegacySettings;
    }
}
