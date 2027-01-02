use std::{
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use app_system_base::{
    Error, Result,
    contract::{MESSAGE_LIMIT, decode},
};
use fuyu_system_image::{Rect, ocr::Recognized};

use super::{Job, Reader, System, TEXT};
use crate::load::MAX_STORED;

pub const OCR_HELPER: &str = "--ocr-helper";

fn failed(error: io::Error) -> Error {
    Error::failed(format!("text recognition helper: {error}"))
}

fn send(mut input: impl Write, bytes: &[u8], region: Option<Rect>) -> io::Result<()> {
    input.write_all(&(bytes.len() as u64).to_le_bytes())?;
    input.write_all(&[u8::from(region.is_some())])?;
    if let Some(area) = region {
        input.write_all(&area.x.to_le_bytes())?;
        input.write_all(&area.y.to_le_bytes())?;
        input.write_all(&area.width.to_le_bytes())?;
        input.write_all(&area.height.to_le_bytes())?;
    }
    input.write_all(bytes)
}

fn number<const N: usize>(input: &mut impl Read) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes).map_err(failed)?;
    Ok(bytes)
}

fn receive(mut input: impl Read) -> Result<(Arc<Vec<u8>>, Option<Rect>)> {
    let size = u64::from_le_bytes(number(&mut input)?);
    if size > MAX_STORED {
        return Err(Error::invalid("the picture is too large"));
    }
    let region = match number::<1>(&mut input)? {
        [0] => None,
        [1] => Some(Rect::new(i32::from_le_bytes(number(&mut input)?), i32::from_le_bytes(number(&mut input)?), u32::from_le_bytes(number(&mut input)?), u32::from_le_bytes(number(&mut input)?))),
        _ => return Err(Error::invalid("unknown picture region")),
    };
    let mut bytes = vec![0; size as usize];
    input.read_exact(&mut bytes).map_err(failed)?;
    Ok((Arc::new(bytes), region))
}

pub fn read_picture() -> Result<Recognized> {
    let (give, take) = mpsc::channel();
    thread::Builder::new()
        .name("fuyu-ocr".into())
        .spawn(move || {
            let answer = receive(io::stdin().lock())
                .and_then(|(bytes, region)| Reader::read(&System, &bytes, region));
            drop(give.send(answer));
        })
        .map_err(failed)?;
    take.recv_timeout(TEXT).map_err(|error| match error {
        mpsc::RecvTimeoutError::Timeout => Error::timeout("text recognition took too long"),
        mpsc::RecvTimeoutError::Disconnected => Error::failed("the text reader stopped"),
    })?
}

pub(super) fn recognize(job: &Job, bytes: &[u8], region: Option<Rect>) -> Result<Recognized> {
    let mut command = Command::new(std::env::current_exe().map_err(failed)?);
    command.arg(OCR_HELPER);
    #[cfg(windows)]
    super::win::hide_console(&mut command);
    run(command, job, bytes, region)
}

struct Helper(Child);

impl Helper {
    fn stop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            drop(self.0.kill());
            drop(self.0.wait());
        }
    }

    fn wait(&mut self, job: &Job) -> Result<()> {
        loop {
            if let Err(error) = job.check() {
                self.stop();
                return Err(error);
            }
            if let Some(status) = self.0.try_wait().map_err(failed)? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(Error::failed("the text recognition helper stopped"))
                };
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.stop();
    }
}

fn transfer_pipe(
    input: impl Write,
    output: impl Read,
    bytes: &[u8],
    region: Option<Rect>,
) -> Result<Recognized> {
    let sent = send(input, bytes, region);
    let mut answer = Vec::new();
    let read = output
        .take(MESSAGE_LIMIT as u64 + 1)
        .read_to_end(&mut answer);
    if let Err(error) = sent {
        if error.kind() == io::ErrorKind::BrokenPipe
            && read.is_ok()
            && !answer.is_empty()
            && answer.len() <= MESSAGE_LIMIT
            && let Ok(decoded) = decode::<Result<Recognized>>(&answer)
        {
            return decoded;
        }
        return Err(failed(error));
    }
    read.map_err(failed)?;
    if answer.len() > MESSAGE_LIMIT {
        return Err(Error::failed("the recognition result is too large"));
    }
    decode::<Result<Recognized>>(&answer).map_err(|error| Error::failed(error.message))?
}

fn run(mut command: Command, job: &Job, bytes: &[u8], region: Option<Rect>) -> Result<Recognized> {
    job.check()?;
    thread::scope(|scope| {
        let mut helper = Helper(
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(failed)?,
        );
        let input = helper.0.stdin.take().ok_or_else(|| Error::failed("no helper input"))?;
        let output = helper.0.stdout.take().ok_or_else(|| Error::failed("no helper output"))?;
        let transfer = thread::Builder::new()
            .name("fuyu-ocr-pipe".into())
            .spawn_scoped(scope, move || transfer_pipe(input, output, bytes, region))
            .map_err(failed)?;
        helper.wait(job)?;
        transfer.join().map_err(|_| Error::failed("the recognition pipe stopped"))?
    })
}

#[cfg(test)]
mod tests {
    use std::{sync::atomic::AtomicBool, time::Instant};

    use app_system_base::Code;

    use super::*;

    #[test]
    fn the_pipe_preserves_the_encoded_picture_and_the_requested_region() {
        let picture = b"\0\r\n\xff";
        for region in [None, Some(Rect::new(-3, 4, 20, 31))] {
            let mut pipe = Vec::new();
            send(&mut pipe, picture, region).unwrap();
            let (bytes, area) = receive(pipe.as_slice()).unwrap();
            assert_eq!(bytes.as_slice(), picture);
            assert_eq!(area, region);
            pipe.pop();
            assert!(receive(pipe.as_slice()).is_err());
        }
        assert_eq!(receive(&(MAX_STORED + 1).to_le_bytes()[..]).unwrap_err().code, Code::Invalid);
    }

    #[test]
    #[ignore = "started as a child by the text recognition test"]
    fn blocked() {
        if std::env::var_os("FUYU_TEST_OCR_BLOCKED").is_none() {
            return;
        }
        io::stderr().write_all(b"ready").unwrap();
        let mut byte = [0];
        let _ = io::stdin().read_exact(&mut byte);
    }

    #[test]
    fn a_timeout_or_cancellation_reaps_the_blocked_helper_before_returning() {
        for code in [Code::Timeout, Code::Gone] {
            let mut helper = Helper(
                Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "ocr::helper::tests::blocked", "--ignored"])
                    .env("FUYU_TEST_OCR_BLOCKED", "1")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap(),
            );
            let mut ready = [0; 5];
            helper.0.stderr.as_mut().unwrap().read_exact(&mut ready).unwrap();
            assert_eq!(&ready, b"ready");
            let job = Job {
                id: 0,
                owner: "a".into(),
                until: Instant::now(),
                cancelled: AtomicBool::new(code == Code::Gone),
            };
            assert_eq!(helper.wait(&job).unwrap_err().code, code);
            assert!(!helper.0.try_wait().unwrap().expect("child still running").success());
        }
    }

    #[test]
    fn broken_pipe_still_reads_the_helpers_structured_error() {
        struct Broken;

        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed early"))
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let reply: Result<Recognized> = Err(Error::invalid("the picture is too large"));
        let stdout = app_system_base::contract::encode(&reply).unwrap();
        let error = transfer_pipe(Broken, stdout.as_slice(), b"data", None).unwrap_err();
        assert_eq!(error.code, Code::Invalid);
    }
}
