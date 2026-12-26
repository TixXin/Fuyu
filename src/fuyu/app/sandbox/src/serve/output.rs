use super::wasi::LINE_LIMIT;

const LOG_LIMIT: usize = 256 << 10;
const LOG_LINES: usize = 1000;

pub struct Output {
    name: &'static str,
    line: Vec<u8>,
    ready: Vec<String>,
    taken: usize,
    lost: usize,
}

impl Output {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            line: Vec::new(),
            ready: Vec::new(),
            taken: 0,
            lost: 0,
        }
    }

    pub fn flush(&mut self) {
        if self.line.is_empty() {
            return;
        }
        if self.ready.len() < LOG_LINES {
            self.ready.push(format!(
                "{}: {}",
                self.name,
                String::from_utf8_lossy(&self.line).trim_end()
            ));
        } else {
            self.lost += self.line.len();
        }
        self.line.clear();
    }

    pub fn take_in(&mut self, bytes: &[u8]) {
        let (kept, lost) = bytes.split_at(bytes.len().min(LOG_LIMIT.saturating_sub(self.taken)));
        self.taken += kept.len();
        self.lost += lost.len();
        for piece in kept.split_inclusive(|byte| *byte == b'\n') {
            let mut rest = piece;
            while !rest.is_empty() {
                let room = LINE_LIMIT.saturating_sub(self.line.len()).max(1);
                let (part, after) = rest.split_at(rest.len().min(room));
                self.line.extend_from_slice(part);
                rest = after;
                if self.line.ends_with(b"\n") || self.line.len() >= LINE_LIMIT {
                    self.flush();
                }
            }
        }
    }

    pub fn take_out(&mut self) -> Vec<String> {
        if self.lost > 0 {
            self.ready.push(format!(
                "{}: dropped {} more bytes in this turn",
                self.name, self.lost
            ));
        }
        (self.taken, self.lost) = (0, 0);
        std::mem::take(&mut self.ready)
    }
}
