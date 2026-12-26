use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::{Arc, Mutex},
};

use app_market::update::Fetch;
use app_system_base::Error;
use app_system_net::Net;
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_net::net::{Chunk, Receive, Request};

const OWNER: &str = "@fuyu/update";
const MOST_TEXT: usize = 1024 * 1024;

pub struct Wire(pub Net);

#[derive(Default)]
struct Got {
    status: u16,
    text: String,
}

fn unfit(status: u16) -> String {
    format!("the server answered {status}")
}

impl Wire {
    fn ask(&self, request: Request, send: impl FnMut(Chunk) -> Result<(), Error> + Send + 'static) -> Result<(), String> {
        futures::executor::block_on(self.0.request(OWNER, request, send)).map_err(|error| error.to_string())
    }

    fn part(&self, url: &str, into: &Path, from: u64, most: u64) -> Result<u16, String> {
        let file = File::options().write(true).create(true).truncate(false).open(into);
        let file = file.map_err(|error| format!("{}: {error}", into.display()))?;
        let headers = (from > 0).then(|| ("Range".to_owned(), format!("bytes={from}-"))).into_iter().collect();
        let request = Request {
            url: url.to_owned(),
            headers,
            receive: Receive::Base64,
            idle_timeout_ms: 30_000,
            total_timeout_ms: 600_000,
            ..Request::default()
        };
        let held = Arc::new(Mutex::new((file, 0_u64, 0_u16)));
        let writing = Arc::clone(&held);
        let asked = self.ask(request, move |chunk| {
            let mut held = writing.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let (file, length, status) = &mut *held;
            let failed = |error: std::io::Error| Error::failed(error.to_string());
            match chunk {
                Chunk::Head { status: answered, .. } => {
                    *status = answered;
                    *length = match answered {
                        200 => 0,
                        206 => from,
                        _ => return Err(Error::failed(unfit(answered))),
                    };
                    file.set_len(*length).map_err(failed)?;
                    file.seek(SeekFrom::Start(*length)).map_err(failed)?;
                }
                Chunk::Bytes { data } => {
                    let bytes = STANDARD.decode(data).map_err(|error| Error::failed(error.to_string()))?;
                    *length += bytes.len() as u64;
                    if *length > most {
                        return Err(Error::failed("the package is too large"));
                    }
                    file.write_all(&bytes).map_err(failed)?;
                }
                _ => {}
            }
            Ok(())
        });
        let status = held.lock().unwrap_or_else(std::sync::PoisonError::into_inner).2;
        match asked {
            Err(_) if status == 416 => Ok(status),
            Err(error) => Err(error),
            Ok(()) => Ok(status),
        }
    }
}

impl Fetch for Wire {
    fn text(&self, url: &str) -> Result<String, String> {
        let got = Arc::new(Mutex::new(Got::default()));
        let into = Arc::clone(&got);
        let request = Request { url: url.to_owned(), total_timeout_ms: 20_000, ..Request::default() };
        self.ask(request, move |chunk| {
            let mut got = into.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match chunk {
                Chunk::Head { status, .. } => got.status = status,
                Chunk::Text { text } if got.text.len() + text.len() <= MOST_TEXT => got.text.push_str(&text),
                Chunk::Text { .. } => return Err(Error::failed("the update list is too large")),
                _ => {}
            }
            Ok(())
        })?;
        let got = std::mem::take(&mut *got.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        if got.status == 200 { Ok(got.text) } else { Err(unfit(got.status)) }
    }

    fn file(&self, url: &str, into: &Path, from: u64, most: u64) -> Result<(), String> {
        match self.part(url, into, from, most)? {
            416 if from > 0 => match self.part(url, into, 0, most)? {
                200 => Ok(()),
                status => Err(unfit(status)),
            },
            200 | 206 => Ok(()),
            status => Err(unfit(status)),
        }
    }
}

#[cfg(test)]
mod tests;
