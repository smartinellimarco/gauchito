pub(crate) fn put(out: &mut Vec<u8>, n: u64) {
    let mut n = n;

    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }

    out.push(n as u8);
}

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.at == self.bytes.len()
    }

    pub(crate) fn number(&mut self) -> Option<u64> {
        let mut n = 0;
        let mut shift = 0;

        while shift < 64 {
            let byte = *self.bytes.get(self.at)?;

            self.at += 1;
            n |= u64::from(byte & 0x7f) << shift;

            if byte < 0x80 {
                return Some(n);
            }

            shift += 7;
        }

        None
    }

    pub(crate) fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(len)?;
        let taken = self.bytes.get(self.at..end)?;

        self.at = end;

        Some(taken)
    }
}

#[cfg(test)]
#[path = "tests/wire.rs"]
mod tests;
