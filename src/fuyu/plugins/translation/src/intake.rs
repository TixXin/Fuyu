use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Id, Read as ReadBlob};
use fuyu_system_desktop::apps::Apps;
use fuyu_system_image::ocr::{Look, Ocr};
use fuyu_system_image::{Bytes, Code, Source};
use fuyu_system_input::clipboard::{Clipboard, Data, Kind, Read};
use serde::de::{Deserialize, IntoDeserializer, value};

use crate::places::may_use_the_clipboard;
use crate::secrets::looks_like_secret;

const MAX_BYTES: u64 = 256 * 1024;

#[derive(Clone)]
pub struct Reader {
    pub clipboard: Arc<dyn Clipboard>,
    pub blob: Arc<dyn Blob>,
    pub ocr: Arc<dyn Ocr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Text(String),
    Nothing,
    NoLanguage,
    Failed(String),
}

impl Found {
    fn of(result: Result<String, Failure>) -> Self {
        match result {
            Ok(text) if text.trim().is_empty() => Self::Nothing,
            Ok(text) => Self::Text(text),
            Err(failure) if failure.is(Code::Unsupported.as_str()) => Self::NoLanguage,
            Err(failure) => Self::Failed(failure.code),
        }
    }
}

impl Reader {
    async fn release(&self, id: u64) {
        if let Err(failure) = self.blob.release(Caller::default(), Id::new(id)).await {
            eprintln!("a blob was not let go: {}", failure.code);
        }
    }

    async fn words(&self, data: Data) -> Result<String, Failure> {
        match data {
            Data::Inline(text) => Ok(text),
            Data::Path(_) => Ok(String::new()),
            Data::Blob(id) => {
                let read = self.blob.read(Caller::default(), ReadBlob::new(id).with_offset(0).with_length(Some(MAX_BYTES))).await;
                self.release(id).await;
                let bytes = read?.0;
                let text = String::from_utf8_lossy(&bytes);
                Ok(text.trim_end_matches(char::REPLACEMENT_CHARACTER).to_owned())
            }
        }
    }

    async fn look(&self, source: Source) -> Result<String, Failure> {
        let held = if let Source::Blob(id) = &source { Some(*id) } else { None };
        let seen = self.ocr.recognize(Caller::default(), Look::new(source).with_region(None)).await;
        if let Some(id) = held {
            self.release(id).await;
        }
        seen.map(|seen| seen.text)
    }

    pub async fn picture(&self, blob: u64) -> Found {
        Found::of(self.look(Source::Blob(blob)).await)
    }

    async fn any(&self, include_private: bool) -> Result<String, Failure> {
        let read = Read::new().with_kinds(vec![Kind::Text, Kind::Image]).with_include_private(include_private).with_seq(None);
        let current = self.clipboard.read(Caller::default(), read).await?;
        let (text, image) = (current.content.text, current.content.image);
        if current.private && !include_private {
            return Ok(String::new());
        }
        let text = match text {
            Some(data) => self.words(data).await?,
            None => String::new(),
        };
        let blob = if let Some(Data::Blob(id)) = &image { Some(*id) } else { None };
        if !text.trim().is_empty() {
            if let Some(id) = blob {
                self.release(id).await;
            }
            return Ok(text);
        }
        let source = match image {
            None => return Ok(String::new()),
            Some(Data::Blob(id)) => Source::Blob(id),
            Some(Data::Path(path)) => Source::Path(path),
            Some(Data::Inline(text)) => {
                let bytes = Bytes::deserialize(text.into_deserializer());
                Source::Bytes(bytes.map_err(|error: value::Error| Failure::new(Failure::BAD_PARAMS, error.to_string()))?)
            }
        };
        self.look(source).await
    }

    pub async fn copied(&self, include_private: bool) -> Found {
        Found::of(self.any(include_private).await)
    }

    pub async fn instead_of_a_selection(&self, apps: &dyn Apps) -> Found {
        let front = apps.front(Caller::default(), ()).await.ok().flatten();
        if !may_use_the_clipboard(front.as_ref()) {
            return Found::Nothing;
        }
        let read = Read::new().with_kinds(vec![Kind::Text]);
        let text = match self.clipboard.read(Caller::default(), read).await {
            Ok(current) if !current.private => match current.content.text {
                Some(data) => self.words(data).await,
                None => Ok(String::new()),
            },
            Ok(_) => Ok(String::new()),
            Err(failure) => Err(failure),
        };
        match Found::of(text) {
            Found::Text(text) if !looks_like_secret(&text) => Found::Text(text),
            _ => Found::Nothing,
        }
    }
}
