use std::{
    io,
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

pub struct Running(Child);

impl Running {
    pub fn is_over(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }

    pub fn end(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }

    pub fn lets_come_up(&self) {}
}

pub fn start(program: &Path, _: &Path, _: &str) -> io::Result<(Running, ChildStdin, ChildStdout)> {
    let mut child = Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    match (child.stdin.take(), child.stdout.take()) {
        (Some(input), Some(output)) => Ok((Running(child), input, output)),
        _ => Err(io::Error::other("no pipes")),
    }
}
