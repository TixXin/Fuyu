//! `charset/v1`: text written in an encoding from before UTF-8, such as GBK, Big5 or Shift-JIS.
//! Mail and old web pages still use them, and the tables are too big for every plugin to carry.

use fuyu_api::{BoxFuture, Caller, Failure, service};
use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "charset/v1";
/// The most bytes of one [`Text`]. Longer ones fail with `bad-params`.
pub const MAX_TEXT: usize = 4 * 1024 * 1024;

/// Bytes and the encoding they are in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Text {
    /// The name as mails and web pages give it, in any case, such as `gb2312`. One that is not
    /// known counts as UTF-8.
    pub charset: String,
    /// The bytes.
    pub data: Bytes,
}

impl Text {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Text { with_charset => charset: String, with_data => data: Bytes });

service! {
    /// Reads older text encodings.
    pub trait Charset as CharsetV1 = "charset/v1" {
        /// The texts in the same order. What does not fit the encoding becomes `U+FFFD`.
        async fn decode(Vec<Text>) -> Vec<String>;
    }
}

/// For plugin tests: knows the texts it is given and reads the rest as UTF-8.
#[derive(Debug, Default)]
pub struct FakeCharset {
    known: Vec<(Text, String)>,
}

impl FakeCharset {
    /// These bytes in this encoding read as `text`.
    #[must_use]
    pub fn knowing(mut self, charset: &str, data: &[u8], text: &str) -> Self {
        let written = Text {
            charset: charset.to_owned(),
            data: Bytes(data.to_vec()),
        };
        self.known.push((written, text.to_owned()));
        self
    }

    fn read(&self, text: &Text) -> String {
        let known = self.known.iter().find(|(written, _)| {
            written.data == text.data && written.charset.eq_ignore_ascii_case(&text.charset)
        });
        known.map_or_else(
            || String::from_utf8_lossy(&text.data.0).into_owned(),
            |(_, read)| read.clone(),
        )
    }
}

impl Charset for FakeCharset {
    fn decode(
        &self,
        _caller: Caller,
        texts: Vec<Text>,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move { Ok(texts.iter().map(|text| self.read(text)).collect()) })
    }
}
