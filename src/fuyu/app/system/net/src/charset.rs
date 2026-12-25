use app_system_base::Error;
use encoding_rs::{BIG5, Encoding, GB18030, UTF_8};
use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_net::charset::{Charset, MAX_TEXT, Text};

pub struct CharsetService;

fn encoding(name: &str) -> &'static Encoding {
    let name = name.trim();
    let windows = ["cp936", "ms936", "windows-936"];
    if windows.iter().any(|alias| name.eq_ignore_ascii_case(alias)) {
        return GB18030;
    }
    if name.eq_ignore_ascii_case("cp950") {
        return BIG5;
    }
    Encoding::for_label_no_replacement(name.as_bytes()).unwrap_or(UTF_8)
}

fn decode(texts: &[Text]) -> Result<Vec<String>, Error> {
    if texts.iter().any(|text| text.data.0.len() > MAX_TEXT) {
        return Err(Error::invalid("the text is too long"));
    }
    let read = |text: &Text| encoding(&text.charset).decode(&text.data.0).0.into_owned();
    Ok(texts.iter().map(read).collect())
}

impl Charset for CharsetService {
    fn decode(
        &self,
        _caller: Caller,
        texts: Vec<Text>,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move { Ok(decode(&texts)?) })
    }
}

#[cfg(test)]
mod tests {
    use fuyu_system_base::Bytes;

    use super::*;

    #[test]
    fn older_encodings_become_text() {
        let text = |charset: &str, data: &[u8]| Text {
            charset: charset.to_owned(),
            data: Bytes(data.to_vec()),
        };
        let read = decode(&[
            text("GB2312", b"\xd3\xca\xbc\xfe"),
            text("cp936", b"\xd3\xca\xbc\xfe"),
            text("big5", b"\xb6\x6c\xa5\xf3"),
            text(" Shift_JIS ", b"\x93\xfa\x96\x7b"),
            text("", "邮件".as_bytes()),
            text("no-such-thing", b"ok\xff"),
        ]);
        let read = read.unwrap();
        let texts = ["邮件", "邮件", "郵件", "日本", "邮件", "ok\u{fffd}"];
        assert_eq!(read, texts);
        assert!(decode(&[text("gbk", &vec![b'a'; MAX_TEXT + 1])]).is_err());
    }
}
