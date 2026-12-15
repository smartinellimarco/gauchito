pub(crate) fn put(out: &mut Vec<u8>, n: u64) {
    let mut n = n;

    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }

    out.push(n as u8);
}

// A list is its count and then its items, and a text its length and then its bytes: said here once
// for writing and once for reading, whatever the items are.
pub(crate) fn put_all<T>(
    out: &mut Vec<u8>,
    items: impl ExactSizeIterator<Item = T>,
    put_one: impl Fn(&mut Vec<u8>, T),
) {
    put(out, items.len() as u64);

    for item in items {
        put_one(out, item);
    }
}

pub(crate) fn put_text(out: &mut Vec<u8>, text: &str) {
    put(out, text.len() as u64);
    out.extend(text.as_bytes());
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

    // A number has one form, the one `put` writes: seven bits a byte, the low ones first, the high
    // bit set on every byte but the last (LEB128, https://en.wikipedia.org/wiki/LEB128). A last
    // byte of zero after others says the same number in more bytes, and bits past the sixty-fourth
    // say nothing, so both are refused.
    pub(crate) fn number(&mut self) -> Option<u64> {
        let mut n = 0;
        let mut shift = 0;

        while shift < 64 {
            let byte = *self.bytes.get(self.at)?;
            let bits = u64::from(byte & 0x7f);

            self.at += 1;

            if bits << shift >> shift != bits || (byte == 0 && shift > 0) {
                return None;
            }

            n |= bits << shift;

            if byte < 0x80 {
                return Some(n);
            }

            shift += 7;
        }

        None
    }

    // The items are pushed one by one: a count read off the wire reserves nothing.
    pub(crate) fn list<T>(&mut self, one: impl Fn(&mut Reader<'a>) -> Option<T>) -> Option<Vec<T>> {
        let mut items = Vec::new();

        for _ in 0..self.number()? {
            items.push(one(self)?);
        }

        Some(items)
    }

    pub(crate) fn text(&mut self) -> Option<String> {
        let len = usize::try_from(self.number()?).ok()?;

        String::from_utf8(self.take(len)?.to_vec()).ok()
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
