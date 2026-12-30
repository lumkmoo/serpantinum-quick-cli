//! vt100 ignores REP (CSI n b), which ncurses programs use for long runs, leaving holes.
//! This writes the repeated characters out before the parser sees them.

#[derive(Default)]
pub struct Repeat {
    escape: Vec<u8>, // an escape sequence being collected
    last: Vec<u8>,   // the last printed character
}

impl Repeat {
    pub fn expand(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        for &b in data {
            if !self.escape.is_empty() {
                self.escape.push(b);
                let csi = self.escape.get(1) == Some(&b'[');
                if csi && self.escape.len() > 2 && (0x40..=0x7e).contains(&b) {
                    let digits = &self.escape[2..self.escape.len() - 1];
                    if b == b'b' && digits.iter().all(u8::is_ascii_digit) {
                        let n: usize = std::str::from_utf8(digits).ok().and_then(|s| s.parse().ok()).unwrap_or(1);
                        for _ in 0..n.clamp(1, 1000) {
                            out.extend_from_slice(&self.last);
                        }
                    } else {
                        out.extend_from_slice(&self.escape);
                    }
                    self.escape.clear();
                } else if (!csi && self.escape.len() >= 2) || self.escape.len() > 64 {
                    // not a CSI sequence: pass it on unchanged
                    out.extend_from_slice(&self.escape);
                    self.escape.clear();
                }
                continue;
            }
            if b == 0x1b {
                self.escape.push(b);
                continue;
            }
            if b >= 0xc0 || (0x20..0x7f).contains(&b) {
                self.last.clear();
                self.last.push(b);
            } else if (0x80..0xc0).contains(&b) {
                self.last.push(b);
            }
            out.push(b);
        }
        out
    }
}
