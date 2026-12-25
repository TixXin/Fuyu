use super::Decode;

/// Undoes a [`Decode`] on data that comes in pieces. What does not belong there is left out, as mail
/// programs do.
#[derive(Debug, Default)]
pub struct Decoder {
    how: Decode,
    held: Vec<u8>,
}

impl Decoder {
    /// One that has seen nothing yet.
    pub fn new(how: Decode) -> Self {
        Self {
            how,
            held: Vec::new(),
        }
    }

    /// Takes the next piece and adds what is known now to `out`.
    pub fn push(&mut self, piece: &[u8], out: &mut Vec<u8>) {
        match self.how {
            Decode::None => out.extend_from_slice(piece),
            Decode::Base64 => piece.iter().for_each(|byte| self.base64(*byte, out)),
            Decode::QuotedPrintable => piece.iter().for_each(|byte| self.quoted(*byte, out)),
        }
    }

    /// Adds what was still held back.
    pub fn finish(mut self, out: &mut Vec<u8>) {
        match self.how {
            Decode::Base64 => self.flush(out),
            Decode::QuotedPrintable if self.held.len() > 1 => out.append(&mut self.held),
            _ => {}
        }
    }

    fn base64(&mut self, byte: u8, out: &mut Vec<u8>) {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => return self.flush(out),
            _ => return,
        };
        self.held.push(value);
        if self.held.len() == 4 {
            self.flush(out);
        }
    }

    fn flush(&mut self, out: &mut Vec<u8>) {
        if let [first, second, rest @ ..] = self.held.as_slice() {
            out.push(first << 2 | second >> 4);
            if let Some(third) = rest.first() {
                out.push(second << 4 | third >> 2);
                if let Some(fourth) = rest.get(1) {
                    out.push(third << 6 | fourth);
                }
            }
        }
        self.held.clear();
    }

    fn quoted(&mut self, byte: u8, out: &mut Vec<u8>) {
        if self.held.is_empty() {
            if byte == b'=' {
                self.held.push(byte);
            } else {
                out.push(byte);
            }
            return;
        }
        if byte == b'\n' {
            self.held.clear();
            return;
        }
        self.held.push(byte);
        let hex = |byte: u8| (byte as char).to_digit(16);
        match self.held.as_slice() {
            [_, b'\r' | b' ' | b'\t'] => {}
            [_, one] if hex(*one).is_some() => {}
            [_, high, low] if hex(*high).is_some() && hex(*low).is_some() => {
                let value = hex(*high).unwrap_or(0) * 16 + hex(*low).unwrap_or(0);
                out.push(value as u8);
                self.held.clear();
            }
            [_, b' ' | b'\t', .., b' ' | b'\t' | b'\r'] => {}
            _ => {
                let last = self.held.pop();
                out.append(&mut self.held);
                if let Some(last) = last {
                    self.quoted(last, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(how: Decode, text: &[u8]) -> Vec<Vec<u8>> {
        [1, 3, text.len().max(1)]
            .map(|size| {
                let mut decoder = Decoder::new(how);
                let mut out = Vec::new();
                text.chunks(size)
                    .for_each(|piece| decoder.push(piece, &mut out));
                decoder.finish(&mut out);
                out
            })
            .to_vec()
    }

    #[test]
    fn pieces_of_any_size_decode_to_the_same() {
        for (how, text, plain) in [
            (Decode::None, "a=\r\nb", "a=\r\nb"),
            (Decode::Base64, "aGVs\r\nbG8=", "hello"),
            (Decode::Base64, "aGVsbG8", "hello"),
            (Decode::Base64, "aA==aQ==", "hi"),
            (Decode::Base64, "", ""),
            (Decode::QuotedPrintable, "a=3Db =\r\nc=\nd", "a=b cd"),
            (Decode::QuotedPrintable, "=E4=BD=a0", "你"),
            (Decode::QuotedPrintable, "soft=  \r\nbreak", "softbreak"),
            (Decode::QuotedPrintable, "1=2 =zz ==41", "1=2 =zz =A"),
            (Decode::QuotedPrintable, "end=", "end"),
        ] {
            for out in decoded(how, text.as_bytes()) {
                assert_eq!(String::from_utf8_lossy(&out), plain, "{text:?}");
            }
        }
    }
}
