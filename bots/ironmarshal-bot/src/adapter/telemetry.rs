//! Bounded UTF-8 logs for Wasm callbacks.

use crate::*;

pub(crate) struct Line {
    pub(crate) buf: [u8; 160],
    pub(crate) len: usize,
}

impl Line {
    pub(crate) fn new() -> Self {
        Self {
            buf: [0; 160],
            len: 0,
        }
    }

    pub(crate) fn text(mut self, text: &str) -> Self {
        let mut end = text.len().min(self.buf.len() - self.len);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[self.len..self.len + end].copy_from_slice(&text.as_bytes()[..end]);
        self.len += end;
        self
    }

    pub(crate) fn num(self, value: i64) -> Self {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        let mut rest = value.unsigned_abs();
        loop {
            at -= 1;
            digits[at] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        let line = if value < 0 { self.text("-") } else { self };
        line.text(core::str::from_utf8(&digits[at..]).unwrap_or("?"))
    }

    pub(crate) fn log(&self) {
        if let Ok(text) = core::str::from_utf8(&self.buf[..self.len]) {
            log(text);
        }
    }
}
