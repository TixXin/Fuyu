use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Bytes;
use fuyu_system_net::tls::{Close, Connect, Decode, Keep, Kept, Read, Start, Write, codes};

use crate::health::MailError;
use crate::services::Tls;

pub const ANSWER_MS: u32 = 20_000;
const CHUNK: u32 = 128 * 1024;
const MAX_ANSWER: usize = 8 * 1024 * 1024;

pub struct Talk {
    tls: Arc<dyn Tls>,
    pub id: u64,
    pub host: String,
    pub port: u16,
    pub proxied: bool,
}

pub fn explain(failure: &Failure, host: &str, port: u16, proxied: bool) -> MailError {
    let at = |key: &str| MailError::HostPort {
        key: key.to_owned(),
        host: host.to_owned(),
        port,
    };
    let blocked = |key: &str| MailError::Port {
        key: key.to_owned(),
        port,
    };
    match failure.code.as_str() {
        codes::CERTIFICATE => MailError::key("error.tlsCert"),
        codes::NO_HOST => MailError::Host {
            key: "error.dns".to_owned(),
            host: host.to_owned(),
        },
        codes::REFUSED => at("error.portBlocked"),
        codes::PROXY => match failure.message.rsplit(' ').next() {
            Some("407") => MailError::key("error.proxyAuth"),
            Some("403") => blocked("error.proxyPortBlocked"),
            Some("502" | "504") => at("error.proxyUpstream"),
            _ => MailError::key("error.proxyUnreachable"),
        },
        "timeout" => MailError::key("error.timeout"),
        "unreachable" => MailError::key("error.offline"),
        "failed" | "gone" if proxied => blocked("error.proxyClosed"),
        "failed" | "gone" => at("error.resetDirect"),
        _ => MailError::Sync {
            detail: failure.code.clone(),
        },
    }
}

impl Talk {
    pub async fn open(
        tls: Arc<dyn Tls>,
        host: &str,
        port: u16,
        proxied: bool,
    ) -> Result<Self, MailError> {
        let start = match port {
            143 => Start::Imap,
            25 | 587 => Start::Smtp,
            _ => Start::AtOnce,
        };
        let request = Connect {
            host: host.to_owned(),
            port,
            start,
            ..Connect::default()
        };
        let opened = tls.connect(Caller::default(), request).await;
        let opened = opened.map_err(|failure| explain(&failure, host, port, proxied))?;
        Ok(Self {
            tls,
            id: opened.id,
            host: host.to_owned(),
            port,
            proxied: opened.proxied,
        })
    }

    pub fn explain(&self, failure: &Failure) -> MailError {
        explain(failure, &self.host, self.port, self.proxied)
    }

    pub async fn say(&self, data: Vec<u8>) -> Result<(), Failure> {
        let write = Write {
            id: self.id,
            data: Bytes(data),
        };
        self.tls.write(Caller::default(), write).await
    }

    async fn take(&self, most: u32, line: bool, timeout_ms: u32) -> Result<Vec<u8>, Failure> {
        let read = Read {
            id: self.id,
            most,
            line,
            timeout_ms,
        };
        let got = self.tls.read(Caller::default(), read).await?;
        if got.data.0.is_empty() || (line && !got.data.0.ends_with(b"\n")) {
            return Err(Failure::new("gone", "the server hung up"));
        }
        Ok(got.data.0)
    }

    pub async fn line(&self, timeout_ms: u32) -> Result<Vec<u8>, Failure> {
        let mut long = Vec::new();
        loop {
            match self.take(CHUNK, true, timeout_ms).await {
                Ok(end) if long.is_empty() => return Ok(end),
                Ok(end) => {
                    long.extend_from_slice(&end);
                    return Ok(long);
                }
                Err(failure) if failure.code == "failed" && long.len() < MAX_ANSWER => {
                    long.extend(self.take(CHUNK, false, timeout_ms).await?);
                }
                Err(failure) => return Err(failure),
            }
        }
    }

    pub async fn exactly(&self, length: u64) -> Result<Vec<u8>, Failure> {
        if length > MAX_ANSWER as u64 {
            return Err(Failure::new("too-long", "the answer is too long"));
        }
        let mut data = Vec::new();
        while (data.len() as u64) < length {
            let left = u32::try_from(length - data.len() as u64).unwrap_or(CHUNK);
            data.extend(self.take(left.min(CHUNK), false, ANSWER_MS).await?);
        }
        Ok(data)
    }

    pub async fn keep(&self, length: u64, decode: Decode) -> Result<Kept, Failure> {
        let keep = Keep {
            id: self.id,
            length,
            decode,
            timeout_ms: 0,
        };
        self.tls.keep(Caller::default(), keep).await
    }

    pub async fn close(self) {
        let _ = self.tls.close(Caller::default(), Close { id: self.id }).await;
    }
}
