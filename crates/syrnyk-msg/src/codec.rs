//! TLS presentation language encoding, as MLS uses it (RFC 9420, section 2.1).
//!
//! Integers are big-endian. A variable-length vector (`opaque value<V>` in the RFC) starts with
//! its length in bytes, written as a variable-size integer of 1, 2 or 4 bytes whose two top bits
//! say the size (RFC 9420, section 2.1.2). The same bytes come out of the `tls_codec` crate that
//! MLS libraries use, so structures written here can later sit inside MLS messages unchanged
//! without a second serializer.
//!
//! The reader is strict, because every byte it reads may come from a stranger: a length must be
//! written in its shortest form, the prefix `0b11` is refused, a vector never runs past the end of
//! the input, and the caller decides how long a vector may be before anything is allocated.

use crate::Error;

/// The largest length a variable-size integer can hold (30 bits, RFC 9420, section 2.1.2).
const MAX_VARINT: usize = (1 << 30) - 1;

/// Builds an encoding by appending fields in order.
#[derive(Debug, Default)]
pub(crate) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// Starts an empty encoding.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Appends one byte.
    pub(crate) fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    /// Appends a big-endian 16-bit integer.
    pub(crate) fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    /// Appends a big-endian 64-bit integer.
    pub(crate) fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    /// Appends bytes whose length both sides already know (`opaque value[N]`).
    pub(crate) fn fixed(&mut self, value: &[u8]) {
        self.bytes.extend_from_slice(value);
    }

    /// Appends a variable-length vector (`opaque value<V>`): its length, then its bytes.
    ///
    /// Every vector this crate writes is far below the 1 GiB the length field can hold (the
    /// largest, a composite signature, is about 35 KB), so a longer one is a programming error.
    pub(crate) fn vector(&mut self, value: &[u8]) -> Result<(), Error> {
        let length = value.len();
        if length > MAX_VARINT {
            return Err(Error::TooLong {
                what: "vector",
                length,
                limit: MAX_VARINT,
            });
        }
        // The casts below cannot truncate: each branch is taken only when the length fits.
        if length < 1 << 6 {
            self.bytes.push(length as u8);
        } else if length < 1 << 14 {
            self.bytes
                .extend_from_slice(&(0x4000 | length as u16).to_be_bytes());
        } else {
            self.bytes
                .extend_from_slice(&(0x8000_0000 | length as u32).to_be_bytes());
        }
        self.bytes.extend_from_slice(value);
        Ok(())
    }

    /// Returns the finished encoding.
    pub(crate) fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// Reads fields in order from untrusted bytes.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Starts reading at the first byte of `bytes`.
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// The bytes not read yet.
    pub(crate) fn rest(&self) -> &'a [u8] {
        self.rest
    }

    /// Takes the next `count` bytes, or fails if fewer are left.
    fn take(&mut self, count: usize, what: &'static str) -> Result<&'a [u8], Error> {
        if self.rest.len() < count {
            return Err(Error::Truncated { what });
        }
        let (taken, rest) = self.rest.split_at(count);
        self.rest = rest;
        Ok(taken)
    }

    /// Reads one byte.
    pub(crate) fn u8(&mut self, what: &'static str) -> Result<u8, Error> {
        let [byte] = self.fixed::<1>(what)?;
        Ok(byte)
    }

    /// Reads a big-endian 16-bit integer.
    pub(crate) fn u16(&mut self, what: &'static str) -> Result<u16, Error> {
        Ok(u16::from_be_bytes(self.fixed(what)?))
    }

    /// Reads a big-endian 64-bit integer.
    pub(crate) fn u64(&mut self, what: &'static str) -> Result<u64, Error> {
        Ok(u64::from_be_bytes(self.fixed(what)?))
    }

    /// Reads `N` bytes whose length both sides already know (`opaque value[N]`).
    pub(crate) fn fixed<const N: usize>(&mut self, what: &'static str) -> Result<[u8; N], Error> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N, what)?);
        Ok(out)
    }

    /// Reads a variable-size length and refuses any form but the shortest one.
    fn length(&mut self, what: &'static str) -> Result<usize, Error> {
        let first = self.u8(what)?;
        let (length, shortest_from) = match first >> 6 {
            0b00 => (usize::from(first), 0),
            0b01 => {
                let second = self.u8(what)?;
                (usize::from(first & 0x3f) << 8 | usize::from(second), 1 << 6)
            }
            0b10 => {
                let tail: [u8; 3] = self.fixed(what)?;
                let value = u32::from_be_bytes([first & 0x3f, tail[0], tail[1], tail[2]]);
                // A u32 always fits in usize on the 32- and 64-bit targets this crate builds for.
                (value as usize, 1 << 14)
            }
            _ => return Err(Error::BadLength { what }),
        };
        if length < shortest_from {
            return Err(Error::BadLength { what });
        }
        Ok(length)
    }

    /// Reads a variable-length vector of at most `limit` bytes. The limit is checked before the
    /// bytes are touched, so a forged length never makes the reader allocate or scan far.
    pub(crate) fn vector(&mut self, what: &'static str, limit: usize) -> Result<&'a [u8], Error> {
        let length = self.length(what)?;
        if length > limit {
            return Err(Error::TooLong {
                what,
                length,
                limit,
            });
        }
        self.take(length, what)
    }

    /// Reads a vector that must be exactly `N` bytes long (a key or a signature of a fixed size).
    pub(crate) fn exact_vector<const N: usize>(
        &mut self,
        what: &'static str,
    ) -> Result<[u8; N], Error> {
        let bytes = self.vector(what, N)?;
        let mut out = [0; N];
        if bytes.len() != N {
            return Err(Error::WrongLength {
                what,
                length: bytes.len(),
                expected: N,
            });
        }
        out.copy_from_slice(bytes);
        Ok(out)
    }

    /// Ends reading: anything left after the last field makes the whole input invalid, so one
    /// value never has two encodings.
    pub(crate) fn finish(self, what: &'static str) -> Result<(), Error> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(Error::TrailingBytes {
                what,
                count: self.rest.len(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded_vector(length: usize) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.vector(&vec![0xab; length]).unwrap();
        writer.finish()
    }

    #[test]
    fn length_prefix_sizes_follow_rfc_9420() {
        // The boundaries of the three forms in RFC 9420, section 2.1.2.
        for (length, prefix) in [(0, 1), (63, 1), (64, 2), (16_383, 2), (16_384, 4)] {
            let bytes = encoded_vector(length);
            assert_eq!(bytes.len(), length + prefix, "length {length}");
            let mut reader = Reader::new(&bytes);
            assert_eq!(reader.vector("test", usize::MAX).unwrap().len(), length);
            reader.finish("test").unwrap();
        }
    }

    #[test]
    fn rfc_9420_varint_examples_decode() {
        // The worked examples under RFC 9420, section 2.1.2 (values 37, 15293 and 494878333).
        let mut reader = Reader::new(&[0x25]);
        assert_eq!(reader.length("t").unwrap(), 37);
        let mut reader = Reader::new(&[0x7b, 0xbd]);
        assert_eq!(reader.length("t").unwrap(), 15_293);
        let mut reader = Reader::new(&[0x9d, 0x7f, 0x3e, 0x7d]);
        assert_eq!(reader.length("t").unwrap(), 494_878_333);
    }

    #[test]
    fn longer_than_needed_length_is_refused() {
        // 37 written in the two-byte form; RFC 9420 requires the shortest one.
        let mut reader = Reader::new(&[0x40, 0x25]);
        assert!(matches!(reader.length("t"), Err(Error::BadLength { .. })));
        let mut reader = Reader::new(&[0x80, 0x00, 0x00, 0x25]);
        assert!(matches!(reader.length("t"), Err(Error::BadLength { .. })));
    }

    #[test]
    fn eight_byte_length_prefix_is_refused() {
        let mut reader = Reader::new(&[0xc0, 0, 0, 0, 0, 0, 0, 1]);
        assert!(matches!(reader.length("t"), Err(Error::BadLength { .. })));
    }

    #[test]
    fn vector_past_the_end_is_truncated_not_read() {
        let mut reader = Reader::new(&[0x05, 1, 2]);
        assert!(matches!(
            reader.vector("t", 100),
            Err(Error::Truncated { .. })
        ));
    }

    #[test]
    fn vector_over_the_limit_is_refused_before_reading() {
        // The length claims a gigabyte; the limit stops it without looking for the bytes.
        let mut reader = Reader::new(&[0xbf, 0xff, 0xff, 0xff]);
        assert!(matches!(
            reader.vector("t", 1024),
            Err(Error::TooLong { .. })
        ));
    }

    #[test]
    fn exact_vector_refuses_a_shorter_one() {
        let bytes = encoded_vector(3);
        let mut reader = Reader::new(&bytes);
        assert!(matches!(
            reader.exact_vector::<4>("t"),
            Err(Error::WrongLength { .. })
        ));
    }

    #[test]
    fn trailing_bytes_are_refused() {
        let reader = Reader::new(&[0]);
        assert!(matches!(
            reader.finish("t"),
            Err(Error::TrailingBytes { count: 1, .. })
        ));
    }
}
