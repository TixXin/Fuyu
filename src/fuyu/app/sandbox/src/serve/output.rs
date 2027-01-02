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

fn incomplete_utf8_tail(bytes: &[u8]) -> usize {
    let from = bytes.len().saturating_sub(3);
    let Some(offset) = bytes[from..].iter().rposition(|b| (*b & 0xc0) != 0x80) else {
        return 0;
    };
    let start = from + offset;
    match std::str::from_utf8(&bytes[start..]) {
        Err(error) if error.valid_up_to() == 0 && error.error_len().is_none() => {
            bytes.len() - start
        }
        _ => 0,
    }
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

    fn flush_line(&mut self) {
        let keep = incomplete_utf8_tail(&self.line);
        if keep == 0 || keep >= self.line.len() {
            self.flush();
            return;
        }
        let tail = self.line.split_off(self.line.len() - keep);
        self.flush();
        self.line = tail;
    }

    pub fn take_in(&mut self, bytes: &[u8]) {
        let cap = LOG_LIMIT.saturating_sub(self.taken);
        let (kept, lost) = bytes.split_at(bytes.len().min(cap));
        self.taken += kept.len();
        self.lost += lost.len();
        for piece in kept.split_inclusive(|byte| *byte == b'\n') {
            let mut rest = piece;
            while !rest.is_empty() {
                let room = LINE_LIMIT.saturating_sub(self.line.len()).max(1);
                let (part, after) = rest.split_at(rest.len().min(room));
                self.line.extend_from_slice(part);
                rest = after;
                if self.line.ends_with(b"\n") {
                    self.flush();
                } else if self.line.len() >= LINE_LIMIT {
                    self.flush_line();
                }
            }
        }
        if !lost.is_empty() {
            let cut = incomplete_utf8_tail(&self.line);
            self.line.truncate(self.line.len() - cut);
            self.lost += cut;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_multibyte_utf8_logs_split_on_character_boundaries() {
        let text = "中".repeat(3000);
        for chunk_size in [text.len(), 8192, 1024, 7, 1] {
            let mut out = Output::new("stdout");
            for chunk in text.as_bytes().chunks(chunk_size) {
                out.take_in(chunk);
            }
            out.flush();
            let lines = out.take_out();
            assert_eq!(lines.len(), 2, "chunk_size={chunk_size}");
            let joined: String = lines
                .iter()
                .map(|line| line.strip_prefix("stdout: ").unwrap())
                .collect();
            assert!(!joined.contains('\u{FFFD}'), "chunk_size={chunk_size}");
            assert_eq!(joined, text, "chunk_size={chunk_size}");
        }

        let huge = "😀".repeat(LOG_LIMIT / 3);
        let mut out = Output::new("stdout");
        for chunk in huge.as_bytes().chunks(1024) {
            out.take_in(chunk);
        }
        out.flush();
        let lines = out.take_out();
        assert!(lines.iter().all(|line| !line.contains('\u{FFFD}')));
    }
}
