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

fn utf8_split(bytes: &[u8], limit: usize) -> Option<usize> {
    if bytes.len() <= limit {
        return Some(bytes.len());
    }
    let mut end = limit;
    while end > 0 && (bytes[end] & 0xc0) == 0x80 {
        end -= 1;
    }
    (end > 0).then_some(end)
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
        let cap = LOG_LIMIT.saturating_sub(self.taken);
        let cut = utf8_split(bytes, cap).unwrap_or_else(|| bytes.len().min(cap));
        let (kept, lost) = bytes.split_at(cut);
        self.taken += kept.len();
        self.lost += lost.len();
        for piece in kept.split_inclusive(|byte| *byte == b'\n') {
            let mut rest = piece;
            while !rest.is_empty() {
                let room = LINE_LIMIT.saturating_sub(self.line.len());
                let cut = match utf8_split(rest, room) {
                    Some(cut) if cut > 0 => cut,
                    _ if !self.line.is_empty() => {
                        self.flush();
                        continue;
                    }
                    _ => rest.len().min(room.max(1)),
                };
                let (part, after) = rest.split_at(cut);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_multibyte_utf8_logs_split_on_character_boundaries() {
        let mut out = Output::new("stdout");
        let text = "中".repeat(3000);
        out.take_in(text.as_bytes());
        out.flush();
        let lines = out.take_out();
        assert_eq!(lines.len(), 2);
        let joined: String = lines
            .iter()
            .map(|line| line.strip_prefix("stdout: ").unwrap())
            .collect();
        assert!(!joined.contains('\u{FFFD}'));
        assert_eq!(joined, text);

        let huge = "中".repeat(LOG_LIMIT / 2);
        out.take_in(huge.as_bytes());
        out.flush();
        let lines = out.take_out();
        assert!(lines.iter().all(|line| !line.contains('\u{FFFD}')));
    }
}
