use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Bytes;
use fuyu_system_net::charset::Text;

use crate::mime::{encoded_word, percent_decode, word_bytes};
use crate::services::Charset;

const GUESS: &str = "gb18030";

#[derive(Debug, PartialEq, Eq)]
struct Foreign {
    from: usize,
    to: usize,
    charset: String,
    data: Vec<u8>,
    percent: bool,
}

fn is_plain(charset: &str) -> bool {
    let name = charset.split('*').next().unwrap_or_default().trim();
    ["", "utf-8", "utf8", "us-ascii", "ascii"].iter().any(|plain| name.eq_ignore_ascii_case(plain))
}

fn foreign_words(text: &str) -> Vec<Foreign> {
    let mut found: Vec<Foreign> = Vec::new();
    let mut at = 0;
    while let Some(next) = text[at..].find("=?") {
        let from = at + next;
        let Some((charset, how, payload, length)) = encoded_word(&text[from..]) else {
            at = from + 2;
            continue;
        };
        at = from + length;
        let Some(data) = word_bytes(how, payload).filter(|_| !is_plain(charset)) else {
            continue;
        };
        let charset = charset.split('*').next().unwrap_or(charset);
        if let Some(last) = found.last_mut()
            && last.charset.eq_ignore_ascii_case(charset)
            && text[last.to..from].bytes().all(|byte| byte.is_ascii_whitespace())
        {
            last.data.extend(data);
            last.to = at;
            continue;
        }
        found.push(Foreign {
            from,
            to: at,
            charset: charset.to_owned(),
            data,
            percent: false,
        });
    }
    let mut at = 0;
    while let Some(next) = text[at..].find("''") {
        let quotes = at + next;
        at = quotes + 2;
        let name = text[..quotes].bytes().rev();
        let name = name.take_while(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(byte));
        let from = quotes - name.count();
        let rest = &text[at..];
        let ends = |ch: char| ch == '"' || ch == ';' || ch.is_ascii_whitespace();
        let to = at + rest.find(ends).unwrap_or(rest.len());
        let charset = &text[from..quotes];
        if !is_plain(charset) && text[at..to].contains('%') {
            found.push(Foreign {
                from,
                to,
                charset: charset.to_owned(),
                data: percent_decode(&text[at..to]),
                percent: true,
            });
        }
    }
    found.sort_by_key(|word| word.from);
    found
}

fn rewrite(text: &str, words: &[(Foreign, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (word, read) in words {
        if word.from < at {
            continue;
        }
        out.push_str(&text[at..word.from]);
        if word.percent {
            out.push_str("UTF-8''");
            for byte in read.bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        } else {
            out.push_str(&format!("=?UTF-8?B?{}?=", STANDARD.encode(read)));
        }
        at = word.to;
    }
    out.push_str(&text[at..]);
    out
}

pub async fn read(charsets: &Arc<dyn Charset>, charset: &str, data: Vec<u8>) -> String {
    let data = match String::from_utf8(data) {
        Ok(text) if is_plain(charset) => return text,
        Ok(text) => text.into_bytes(),
        Err(bad) => bad.into_bytes(),
    };
    let charset = if is_plain(charset) { GUESS } else { charset };
    let ask = vec![Text {
        charset: charset.to_owned(),
        data: Bytes(data.clone()),
    }];
    let read = charsets.decode(Caller::default(), ask).await.ok();
    let read = read.and_then(|mut texts| texts.pop());
    read.unwrap_or_else(|| String::from_utf8_lossy(&data).into_owned())
}

pub async fn in_utf8(charsets: &Arc<dyn Charset>, data: Vec<u8>) -> String {
    let text = read(charsets, "", data).await;
    let words = foreign_words(&text);
    if words.is_empty() {
        return text;
    }
    let ask = |word: &Foreign| Text {
        charset: word.charset.clone(),
        data: Bytes(word.data.clone()),
    };
    let asked = words.iter().map(ask).collect();
    match charsets.decode(Caller::default(), asked).await {
        Ok(read) => {
            let words: Vec<_> = words.into_iter().zip(read).collect();
            rewrite(&text, &words)
        }
        Err(_) => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mime::{decode_rfc2047, decode_rfc2231_filename};

    #[test]
    fn older_words_are_rewritten_in_place() {
        let text = "Subject: hi =?GB2312?B?08o=?=\r\n =?gb2312?Q?=BC=FE?= =?utf-8?B?5Lu2?= end\r\n";
        let words = foreign_words(text);
        assert_eq!(words.len(), 1);
        assert_eq!((words[0].charset.as_str(), &words[0].data[..]), ("GB2312", &b"\xd3\xca\xbc\xfe"[..]));
        let words: Vec<_> = words.into_iter().map(|word| (word, "邮件".to_owned())).collect();
        let text = rewrite(text, &words);
        assert_eq!(decode_rfc2047(text.trim()), "Subject: hi 邮件件 end");

        let name = r#"("filename*" "gb18030''%D3%CA.txt" "x" "utf-8''%E4%BB%B6")"#;
        let words = foreign_words(name);
        assert_eq!(words.len(), 1);
        let words: Vec<_> = words.into_iter().map(|word| (word, "邮.txt".to_owned())).collect();
        let name = rewrite(name, &words);
        let value = name.split('"').nth(3).unwrap();
        assert_eq!(decode_rfc2231_filename(value), "邮.txt");
        assert!(foreign_words("=? =?x? it''s fine =?gbk?B?bad word?=").is_empty());
    }
}
