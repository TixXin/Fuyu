use fuyu_plugin::Failure;
use fuyu_system_net::tls::{Decode, Kept};

use super::talk::{ANSWER_MS, Talk};
use crate::backend::{AccountEndpoint, BackendFailure};
use crate::health::{MailError, classify_error};
use crate::imap::{ID_COMMAND, Sexp, parse_sexp, server_supports_id};

const MAX_REPLIES: usize = 20_000;

pub enum Stop {
    Refused(BackendFailure),
    Broken(BackendFailure),
}

pub type Said<T> = Result<T, Stop>;

pub fn refuse<T>(key: &str) -> Said<T> {
    Err(Stop::Refused(BackendFailure::Classified(MailError::key(key))))
}

#[derive(Debug, Default)]
pub struct Reply {
    pub text: Vec<u8>,
    pub kept: Option<Kept>,
}

pub struct Session {
    pub talk: Talk,
    pub secret: String,
    pub server: String,
    pub capabilities: Vec<String>,
    greeted: bool,
    tag: u32,
}

pub struct Inbox {
    pub validity: u32,
    pub exists: u32,
}

fn literal_length(line: &[u8]) -> Option<(usize, u64)> {
    let body = line.strip_suffix(b"\n")?;
    let body = body.strip_suffix(b"\r").unwrap_or(body);
    let inner = body.strip_suffix(b"}")?;
    let open = inner.iter().rposition(|byte| *byte == b'{')?;
    let digits = std::str::from_utf8(&inner[open + 1..]).ok()?;
    Some((open, digits.trim_end_matches('+').parse().ok()?))
}

fn quote_into(out: &mut Vec<u8>, data: &[u8]) {
    out.push(b'"');
    for &byte in data {
        if matches!(byte, b'"' | b'\\') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out.push(b'"');
}

fn login_parts(email: &str, secret: &str) -> Vec<Vec<u8>> {
    let mut parts = vec![b"LOGIN ".to_vec()];
    for (index, word) in [email, secret].into_iter().enumerate() {
        if index > 0
            && let Some(last) = parts.last_mut()
        {
            last.push(b' ');
        }
        let plain = word.bytes().all(|byte| (0x20..0x7f).contains(&byte));
        if let Some(last) = parts.last_mut() {
            if plain {
                quote_into(last, word.as_bytes());
                continue;
            }
            last.extend_from_slice(format!("{{{}}}\r\n", word.len()).as_bytes());
        }
        parts.push(word.as_bytes().to_vec());
    }
    parts
}

pub fn untagged<'a>(text: &'a [u8], word: &str) -> Option<&'a [u8]> {
    let rest = text.strip_prefix(b"* ")?;
    let (head, tail) = rest.split_at_checked(word.len())?;
    head.eq_ignore_ascii_case(word.as_bytes())
        .then_some(tail)
        .filter(|tail| tail.first().is_none_or(|next| b" \r\n".contains(next)))
}

pub fn numbered(text: &[u8]) -> Option<(u32, String, &[u8])> {
    let rest = text.strip_prefix(b"* ")?;
    let space = rest.iter().position(|byte| *byte == b' ')?;
    let number = std::str::from_utf8(&rest[..space]).ok()?.parse().ok()?;
    let rest = &rest[space + 1..];
    let end = rest.iter().position(u8::is_ascii_whitespace);
    let (word, rest) = rest.split_at(end.unwrap_or(rest.len()));
    Some((number, String::from_utf8_lossy(word).to_ascii_uppercase(), rest))
}

fn number_after(text: &str, name: &str) -> Option<u32> {
    let upper = text.to_ascii_uppercase();
    let rest = &upper[upper.find(name)? + name.len()..];
    let rest = rest.trim_start();
    let end = rest.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

impl Session {
    pub async fn sign_in(talk: Talk, endpoint: &AccountEndpoint) -> Result<Self, BackendFailure> {
        let mut session = Self {
            greeted: talk.port == 143,
            talk,
            secret: endpoint.secret.clone(),
            server: endpoint.imap_server.clone(),
            capabilities: Vec::new(),
            tag: 0,
        };
        match session.introduce(&endpoint.email).await {
            Ok(()) => Ok(session),
            Err(Stop::Refused(why) | Stop::Broken(why)) => {
                session.talk.close().await;
                Err(why)
            }
        }
    }

    async fn introduce(&mut self, email: &str) -> Said<()> {
        if !self.greeted {
            let greeting = self.reply(ANSWER_MS, None).await?;
            if untagged(&greeting.text, "BYE").is_some() || !greeting.text.starts_with(b"* ") {
                return Err(Stop::Broken(self.unhappy("GREETING", &greeting.text)));
            }
        }
        let secret = self.secret.clone();
        let signed_in = self.exchange("LOGIN", login_parts(email, &secret), None).await;
        if let Err(Stop::Refused(why)) = signed_in {
            let BackendFailure::Raw { step, message, .. } = &why else {
                return Err(Stop::Refused(why));
            };
            let (host, port) = (&self.talk.host, self.talk.port);
            let error = classify_error(step, message, host, port, false, false, &[&secret, email]);
            let error = match error.code_key() {
                "error.rateLimited" => error,
                _ => MailError::key("error.imapRefused"),
            };
            return Err(Stop::Refused(BackendFailure::Classified(error)));
        }
        signed_in?;
        for reply in self.command("CAPABILITY", "CAPABILITY").await? {
            if let Some(words) = untagged(&reply.text, "CAPABILITY") {
                let words = String::from_utf8_lossy(words);
                self.capabilities = words.split_whitespace().map(str::to_owned).collect();
            }
        }
        if server_supports_id(&self.capabilities)
            && let Err(Stop::Broken(why)) = self.command("ID", ID_COMMAND).await
        {
            return Err(Stop::Broken(why));
        }
        Ok(())
    }

    pub fn broken(&self, failure: &Failure) -> Stop {
        Stop::Broken(BackendFailure::Classified(self.talk.explain(failure)))
    }

    fn unhappy(&self, step: &str, text: &[u8]) -> BackendFailure {
        BackendFailure::Raw {
            step: step.to_owned(),
            message: String::from_utf8_lossy(text).trim().to_owned(),
            via_proxy: false,
        }
    }

    pub async fn say(&self, text: &str) -> Said<()> {
        let sent = self.talk.say(text.as_bytes().to_vec()).await;
        sent.map_err(|failure| self.broken(&failure))
    }

    pub async fn hear(&self, timeout_ms: u32) -> Result<Vec<u8>, Failure> {
        self.talk.line(timeout_ms).await
    }

    async fn reply(&self, timeout_ms: u32, keep: Option<Decode>) -> Said<Reply> {
        let heard = self.read_reply(timeout_ms, keep).await;
        heard.map_err(|failure| self.broken(&failure))
    }

    async fn read_reply(&self, timeout_ms: u32, keep: Option<Decode>) -> Result<Reply, Failure> {
        let mut reply = Reply::default();
        loop {
            let line = self.talk.line(timeout_ms).await?;
            let Some((before, length)) = literal_length(&line) else {
                reply.text.extend_from_slice(&line);
                return Ok(reply);
            };
            reply.text.extend_from_slice(&line[..before]);
            match keep {
                Some(decode) if length > 0 && reply.kept.is_none() => {
                    reply.kept = Some(self.talk.keep(length, decode).await?);
                    reply.text.extend_from_slice(b"NIL");
                }
                _ => {
                    let data = self.talk.exactly(length).await?;
                    if reply.text.len() + data.len() > 8 * 1024 * 1024 {
                        return Err(Failure::new("too-long", "the answer is too long"));
                    }
                    quote_into(&mut reply.text, &data);
                }
            }
        }
    }

    pub fn next_tag(&mut self) -> String {
        self.tag += 1;
        format!("A{}", self.tag)
    }

    pub fn answer(&self, tag: &str, step: &str, text: &[u8]) -> Option<Said<()>> {
        let rest = text.strip_prefix(tag.as_bytes())?.strip_prefix(b" ")?;
        let fine = rest.get(..2).is_some_and(|word| word.eq_ignore_ascii_case(b"OK"));
        Some(if fine {
            Ok(())
        } else {
            Err(Stop::Refused(self.unhappy(step, rest)))
        })
    }

    pub async fn command(&mut self, step: &str, text: &str) -> Said<Vec<Reply>> {
        self.exchange(step, vec![text.as_bytes().to_vec()], None).await
    }

    pub async fn command_keeping(
        &mut self,
        step: &str,
        text: &str,
        decode: Decode,
    ) -> Said<Vec<Reply>> {
        self.exchange(step, vec![text.as_bytes().to_vec()], Some(decode)).await
    }

    async fn exchange(
        &mut self,
        step: &str,
        parts: Vec<Vec<u8>>,
        keep: Option<Decode>,
    ) -> Said<Vec<Reply>> {
        let tag = self.next_tag();
        let mut replies = Vec::new();
        let last = parts.len().saturating_sub(1);
        for (index, part) in parts.into_iter().enumerate() {
            let mut data = Vec::new();
            if index == 0 {
                data.extend_from_slice(format!("{tag} ").as_bytes());
            }
            data.extend(part);
            if index == last {
                data.extend_from_slice(b"\r\n");
            }
            let sent = self.talk.say(data).await;
            sent.map_err(|failure| self.broken(&failure))?;
            if index == last {
                break;
            }
            loop {
                let reply = self.reply(ANSWER_MS, None).await?;
                if reply.text.starts_with(b"+") {
                    break;
                }
                if let Some(answer) = self.answer(&tag, step, &reply.text) {
                    answer?;
                }
            }
        }
        loop {
            let reply = self.reply(ANSWER_MS, keep).await?;
            if let Some(answer) = self.answer(&tag, step, &reply.text) {
                return answer.map(|()| replies);
            }
            if untagged(&reply.text, "BYE").is_some() {
                return Err(Stop::Broken(self.unhappy(step, &reply.text)));
            }
            if replies.len() >= MAX_REPLIES {
                return Err(self.broken(&Failure::new("too-long", "too many replies")));
            }
            replies.push(reply);
        }
    }

    pub async fn open_inbox(&mut self, to_change: bool, expected: Option<u32>) -> Said<Inbox> {
        let step = if to_change { "SELECT" } else { "EXAMINE" };
        let mut inbox = Inbox {
            validity: 0,
            exists: 0,
        };
        for reply in self.command(step, &format!("{step} \"INBOX\"")).await? {
            if let Some((count, word, _)) = numbered(&reply.text) {
                if word == "EXISTS" {
                    inbox.exists = count;
                }
            } else if let Some(found) =
                number_after(&String::from_utf8_lossy(&reply.text), "[UIDVALIDITY ")
            {
                inbox.validity = found;
            }
        }
        if inbox.validity == 0 {
            return Err(Stop::Refused(self.unhappy(step, b"no UIDVALIDITY")));
        }
        match expected {
            Some(expected) if expected != inbox.validity => refuse("error.inboxChanged"),
            _ => Ok(inbox),
        }
    }

    pub async fn unseen(&mut self) -> Said<u32> {
        let replies = self.command("STATUS", "STATUS \"INBOX\" (UNSEEN)").await?;
        let count = replies.iter().find_map(|reply| {
            let rest = untagged(&reply.text, "STATUS")?;
            number_after(&String::from_utf8_lossy(rest), "UNSEEN ")
        });
        count.ok_or_else(|| Stop::Refused(self.unhappy("STATUS", b"no UNSEEN")))
    }
}

#[derive(Debug)]
pub struct Fetched {
    pub uid: u32,
    pub items: Vec<Sexp>,
}

impl Fetched {
    pub fn read(text: &str) -> Option<Self> {
        let rest = text.strip_prefix("* ")?;
        let list = &rest[rest.find('(')?..];
        let Some(Sexp::List(items)) = parse_sexp(list) else {
            return None;
        };
        let mut found = Self {
            uid: 0,
            items,
        };
        found.uid = found.item("UID").and_then(Sexp::as_u64)?.try_into().ok()?;
        Some(found)
    }

    pub fn item(&self, name: &str) -> Option<&Sexp> {
        let named = |item: &Sexp| {
            let word = item.as_str().unwrap_or_default();
            word.get(..name.len()).is_some_and(|head| head.eq_ignore_ascii_case(name))
        };
        self.items.as_chunks().0.iter().find(|[key, _]| named(key)).map(|[_, value]| value)
    }

    pub fn seen(&self) -> bool {
        let flags = self.item("FLAGS").and_then(Sexp::as_list).unwrap_or_default();
        let mut words = flags.iter().filter_map(Sexp::as_str);
        words.any(|flag| flag.eq_ignore_ascii_case("\\Seen"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_never_lets_the_code_end_the_command() {
        assert_eq!(login_parts("a@b.test", r#"x"\y"#), [br#"LOGIN "a@b.test" "x\"\\y""#.to_vec()]);
        let parts = login_parts("a@b.test", "码\r\n");
        let parts: Vec<_> = parts.iter().map(|part| String::from_utf8_lossy(part)).collect();
        assert_eq!(parts, ["LOGIN \"a@b.test\" {5}\r\n", "码\r\n"]);
    }

    #[test]
    fn replies_are_told_apart() {
        assert_eq!(literal_length(b"* 1 FETCH (BODY[1] {12}\r\n"), Some((19, 12)));
        assert_eq!(literal_length(b"* OK {no}\r\n"), None);
        assert_eq!(untagged(b"* status INBOX\r\n", "STATUS"), Some(&b" INBOX\r\n"[..]));
        assert_eq!(untagged(b"* STATUSES\r\n", "STATUS"), None);
        assert_eq!(numbered(b"* 23 EXISTS\r\n").map(|found| (found.0, found.1)), Some((23, "EXISTS".to_owned())));
        assert_eq!(number_after("* OK [UidValidity 77] fine", "[UIDVALIDITY "), Some(77));
        let text = r#"* 2 FETCH (UID 9 FLAGS (\Seen $x) BODY[HEADER]<0> "a \"b\"")"#;
        let found = Fetched::read(text).unwrap();
        assert_eq!((found.uid, found.seen()), (9, true));
        assert_eq!(found.item("BODY[").and_then(Sexp::as_str), Some("a \"b\""));
        assert!(Fetched::read("* 2 FETCH (FLAGS ())").is_none());
    }
}
