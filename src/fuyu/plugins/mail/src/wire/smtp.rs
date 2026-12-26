use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use fuyu_plugin::Failure;

use super::talk::{ANSWER_MS, Talk};
use crate::backend::{BackendFailure, SmtpSendRequest};
use crate::health::{MailError, classify_error};
use crate::mime::civil_from_days;

const TAKEN_MS: u32 = 120_000;
const MAX_LINES: usize = 200;

struct Answer {
    code: u16,
    text: String,
}

struct Post<'a> {
    talk: &'a Talk,
    request: &'a SmtpSendRequest,
}

type Sent<T> = Result<T, MailError>;

impl Post<'_> {
    async fn answer(&self, timeout_ms: u32) -> Sent<Answer> {
        let mut text = String::new();
        for _ in 0..MAX_LINES {
            let line = self.talk.line(timeout_ms).await;
            let line = line.map_err(|failure| self.talk.explain(&failure))?;
            let line = String::from_utf8_lossy(&line);
            text.push_str(line.trim_end());
            let code = line.get(..3).and_then(|code| code.parse().ok());
            match (code, line.as_bytes().get(3)) {
                (Some(_), Some(b'-')) => text.push('\n'),
                (Some(code), _) => return Ok(Answer { code, text }),
                (None, _) => break,
            }
        }
        Err(self.talk.explain(&Failure::new("failed", "not an SMTP answer")))
    }

    fn refused(&self, step: &str, answer: &Answer) -> MailError {
        let endpoint = &self.request.endpoint;
        let secrets = [endpoint.secret.as_str(), endpoint.email.as_str()];
        let text = format!(" {}", answer.text);
        let error = classify_error(step, &text, &self.talk.host, self.talk.port, false, true, &secrets);
        match error.code_key() {
            "error.rateLimited" => error,
            _ if answer.code >= 500 => MailError::key("error.smtpRefused"),
            _ => error,
        }
    }

    async fn tell(&self, step: &str, line: &str, wanted: u16) -> Sent<Answer> {
        let sent = self.talk.say(format!("{line}\r\n").into_bytes()).await;
        sent.map_err(|failure| self.talk.explain(&failure))?;
        let answer = self.answer(ANSWER_MS).await?;
        if answer.code / 10 == wanted / 10 {
            Ok(answer)
        } else {
            Err(self.refused(step, &answer))
        }
    }

    async fn sign_in(&self, hello: &str) -> Sent<()> {
        let endpoint = &self.request.endpoint;
        let ways = hello.lines().filter_map(|line| line.get(4..)).find_map(|line| {
            let line = line.to_ascii_uppercase();
            line.strip_prefix("AUTH").map(str::to_owned)
        });
        let ways = ways.unwrap_or_default();
        let has = |way: &str| ways.split([' ', '=']).any(|word| word == way);
        let packed = |text: &str| STANDARD.encode(text);
        if has("LOGIN") && !has("PLAIN") {
            self.tell("AUTH", "AUTH LOGIN", 334).await?;
            self.tell("AUTH", &packed(&endpoint.email), 334).await?;
            self.tell("AUTH", &packed(&endpoint.secret), 235).await?;
        } else {
            let both = format!("\0{}\0{}", endpoint.email, endpoint.secret);
            self.tell("AUTH", &format!("AUTH PLAIN {}", packed(&both)), 235).await?;
        }
        Ok(())
    }

    async fn run(&self, now_ms: i64) -> Sent<()> {
        if self.talk.port != 587 && self.talk.port != 25 {
            let greeting = self.answer(ANSWER_MS).await?;
            if greeting.code != 220 {
                return Err(self.refused("GREETING", &greeting));
            }
        }
        let hello = self.tell("EHLO", "EHLO [127.0.0.1]", 250).await?;
        self.sign_in(&hello.text).await?;
        let from = format!("MAIL FROM:<{}>", self.request.from);
        self.tell("MAIL FROM", &from, 250).await?;
        for recipient in &self.request.recipients {
            self.tell("RCPT TO", &format!("RCPT TO:<{recipient}>"), 250).await?;
        }
        self.tell("DATA", "DATA", 354).await?;
        let sent = self.talk.say(letter(self.request, now_ms).into_bytes()).await;
        sent.map_err(|failure| self.talk.explain(&failure))?;
        let answer = self.answer(TAKEN_MS).await?;
        if answer.code / 100 != 2 {
            return Err(self.refused("DATA", &answer));
        }
        let _ = self.talk.say(b"QUIT\r\n".to_vec()).await;
        Ok(())
    }
}

fn date(now_ms: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let seconds = now_ms.div_euclid(1000);
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    let week = DAYS[usize::try_from(days.rem_euclid(7)).unwrap_or(0)];
    let month = MONTHS[(month as usize - 1).min(11)];
    let (hour, minute, second) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{week}, {day:02} {month} {year} {hour:02}:{minute:02}:{second:02} +0000")
}

fn letter(request: &SmtpSendRequest, now_ms: i64) -> String {
    let mark = request.rfc822.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |mark, byte| {
        (mark ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    let domain = request.from.rsplit('@').next().unwrap_or("localhost");
    let mut out = format!("Date: {}\r\nMessage-ID: <{now_ms:x}.{mark:x}@{domain}>\r\n", date(now_ms));
    for line in request.rfc822.split("\r\n") {
        if line.starts_with('.') {
            out.push('.');
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str(".\r\n");
    out
}

pub async fn send(talk: Talk, request: &SmtpSendRequest, now_ms: i64) -> Result<(), BackendFailure> {
    let post = Post {
        talk: &talk,
        request,
    };
    let sent = post.run(now_ms).await;
    talk.close().await;
    sent.map_err(BackendFailure::Classified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mime::parse_mail_date;

    #[test]
    fn dates_read_back_as_the_same_moment() {
        assert_eq!(date(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        for at in [951_782_400_000, 1_798_204_212_000, 4_102_444_799_000] {
            assert_eq!(parse_mail_date(&date(at)), Some(at));
        }
    }
}
