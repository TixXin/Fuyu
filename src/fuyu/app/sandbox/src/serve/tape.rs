use std::{
    collections::VecDeque,
    fs::File,
    io::{Error, Result},
    path::Path,
    sync::{Arc, mpsc as std_mpsc},
};

use super::{
    machine::{Gone, Load, Machine},
    seat::Seat,
    veil,
};
use crate::frame::{Frame, GONE, HOST, LOAD, TURN};

const LONGEST: usize = 32 << 20;

#[derive(Default)]
pub enum Tape {
    #[default]
    Off,
    Recording {
        file: File,
        length: usize,
    },
    Playing(VecDeque<Frame>),
}

pub struct Host {
    pub code: u32,
    pub writes: Vec<(u32, Vec<u8>)>,
}

impl Host {
    fn pack(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (at, written) in &self.writes {
            bytes.extend_from_slice(&at.to_le_bytes());
            bytes.extend_from_slice(&(written.len() as u32).to_le_bytes());
            bytes.extend_from_slice(written);
        }
        bytes
    }

    fn unpack(frame: &Frame) -> Option<Self> {
        let mut rest = frame.bytes.as_slice();
        let mut writes = Vec::new();
        while !rest.is_empty() {
            let (at, after) = rest.split_first_chunk::<4>()?;
            let (length, after) = after.split_first_chunk::<4>()?;
            let (written, after) = after.split_at_checked(u32::from_le_bytes(*length) as usize)?;
            writes.push((u32::from_le_bytes(*at), written.to_vec()));
            rest = after;
        }
        Some(Self {
            code: frame.copy,
            writes,
        })
    }
}

fn private(path: &Path) -> Result<File> {
    let mut options = File::options();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

impl Tape {
    pub fn record(path: &Path, load: &Load) -> Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut tape = Self::Recording {
            file: private(path)?,
            length: 0,
        };
        tape.add(LOAD, 0, serde_json::to_vec(load).map_err(Error::other)?);
        Ok(tape)
    }

    pub fn on(&self) -> bool {
        matches!(self, Self::Recording { .. })
    }

    pub fn plays(&self) -> bool {
        matches!(self, Self::Playing(_))
    }

    fn add(&mut self, op: u8, number: u32, bytes: Vec<u8>) {
        let Self::Recording { file, length } = self else {
            return;
        };
        *length += bytes.len() + 9;
        if *length > LONGEST || Frame::new(op, number, bytes).write(file).is_err() {
            let _ = file.set_len(0);
            *self = Self::Off;
        }
    }

    pub fn turn(&mut self, messages: u32, batch: &[u8]) {
        if self.on() {
            self.add(TURN, messages, veil::batch(batch));
        }
    }

    pub fn host(&mut self, host: &Host) {
        self.add(HOST, host.code, host.pack());
    }

    pub fn gone(&mut self, gone: &Gone) {
        self.add(GONE, 0, serde_json::to_vec(gone).unwrap_or_default());
    }

    pub fn next_host(&mut self) -> Option<Host> {
        self.next(HOST).as_ref().and_then(Host::unpack)
    }

    fn next(&mut self, op: u8) -> Option<Frame> {
        let Self::Playing(frames) = self else {
            return None;
        };
        frames.pop_front_if(|frame| frame.op == op)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Replayed {
    pub turns: Vec<(Vec<u8>, Vec<u8>)>,
    pub lines: Vec<String>,
    pub was: Option<String>,
    pub now: Option<String>,
}

fn frames(path: &Path) -> Result<VecDeque<Frame>> {
    let mut input = std::io::BufReader::new(File::open(path)?);
    let mut frames = VecDeque::new();
    while let Ok(frame) = Frame::read(&mut input) {
        frames.push_back(frame);
    }
    Ok(frames)
}

fn join_pieces(mut pieces: Vec<Vec<u8>>) -> Vec<u8> {
    if pieces.len() <= 1 {
        return pieces.pop().unwrap_or_default();
    }
    let mut joined = vec![b'['];
    for (index, piece) in pieces.into_iter().enumerate() {
        let inner = piece
            .strip_prefix(b"[")
            .and_then(|rest| rest.strip_suffix(b"]"))
            .unwrap_or(&piece);
        if index > 0 && !inner.is_empty() {
            joined.push(b',');
        }
        joined.extend_from_slice(inner);
    }
    joined.push(b']');
    joined
}

pub fn replay(path: &Path) -> std::result::Result<Replayed, String> {
    let mut frames = frames(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let load: Load = frames
        .pop_front_if(|frame| frame.op == LOAD)
        .and_then(|frame| serde_json::from_slice(&frame.bytes).ok())
        .ok_or_else(|| format!("{} is not a recording", path.display()))?;
    let said = |gone: &Gone| format!("{:?}: {}", gone.why, gone.detail);
    let mut replayed = Replayed {
        was: frames
            .back()
            .filter(|frame| frame.op == GONE)
            .and_then(|frame| serde_json::from_slice(&frame.bytes).ok())
            .map(|gone| said(&gone)),
        ..Replayed::default()
    };
    let (up, _nobody) = std_mpsc::channel();
    let seat = Arc::new(Seat::new(up, 0));
    let mut machine = match Machine::new(&load, &seat, Tape::Playing(frames)) {
        Ok(machine) => machine,
        Err(gone) => {
            replayed.now = Some(said(&gone));
            return Ok(replayed);
        }
    };
    if let Err(gone) = machine.begin() {
        replayed.lines = machine.finish_lines();
        replayed.now = Some(said(&gone));
        return Ok(replayed);
    }
    while let Some(turn) = machine.tape().next(TURN) {
        let answer = machine.turn(turn.copy, &turn.bytes);
        replayed.lines.extend(machine.take_lines());
        match answer {
            Ok(pieces) => replayed.turns.push((turn.bytes, join_pieces(pieces))),
            Err(fell) => {
                replayed.turns.push((turn.bytes, join_pieces(fell.pieces)));
                replayed.now = Some(said(&fell.gone));
                break;
            }
        }
    }
    replayed.lines.extend(machine.finish_lines());
    if matches!(machine.tape(), Tape::Playing(left) if left.iter().any(|frame| frame.op != GONE)) {
        return Err(format!(
            "after {} turns the replay went another way than the recording",
            replayed.turns.len()
        ));
    }
    Ok(replayed)
}
