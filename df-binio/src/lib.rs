#![doc = include_str!("guide.md")]

use std::borrow::Cow;
use std::fmt;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

/// Explains why reading or writing a binary record failed.
///
/// Match [`Error::Truncated`] to compare the requested size with the available
/// bytes. For [`Error::Invalid`], inspect the message for the format rule or
/// encoding limit that failed.
///
/// Use the field path (for example, `meshes[2].vertex_count`) to identify
/// the affected record and the zero-based offset to inspect the input slice
/// or output buffer. A compound read can fail partway through a field.
/// For example, a short variable-length integer payload reports the offset
/// immediately after its header.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A field runs past the end of the input.
    #[error("{format}: {field} at 0x{offset:x} needs {need} bytes, but only {left} are left")]
    Truncated {
        /// The format being read (`"dme"`).
        format: &'static str,
        /// Field name prefixed by enclosing records from [`Reader::within`] or [`Reader::push`].
        field: String,
        /// Start of the failed read, possibly after a variable integer header.
        offset: usize,
        /// Number of bytes requested by the failed read.
        need: u64,
        /// Number of input bytes available at the reported offset.
        left: usize,
    },
    /// A field holds a value outside its permitted range or violates a format rule.
    #[error("{format}: {field} at 0x{offset:x}: {message}")]
    Invalid {
        /// The format being read or written.
        format: &'static str,
        /// Path of the field that failed. [`Writer`] methods report the name you pass.
        field: String,
        /// Position of the invalid field in the input or output.
        offset: usize,
        /// Explanation of the violated format rule or encoding limit.
        message: String,
    },
}

/// A result with [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// A cursor over a byte slice, with a field-path stack for error messages.
///
/// A read that returns [`Error::Truncated`] leaves the cursor where it was,
/// except that [`Reader::uvar`] and [`Reader::svar`] keep the first byte once
/// they have read it. [`Reader::count`] and [`Reader::magic`] also advance past
/// a value they read in full and then reject with [`Error::Invalid`].
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    format: &'static str,
    path: Vec<String>,
}

/// Shows the cursor state and input length, not the input bytes.
impl fmt::Debug for Reader<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader")
            .field("format", &self.format)
            .field("pos", &self.pos)
            .field("len", &self.data.len())
            .field("path", &self.path)
            .finish()
    }
}

impl<'a> Reader<'a> {
    /// A reader at the start of `data`, for the named format.
    pub fn new(format: &'static str, data: &'a [u8]) -> Self {
        Reader {
            data,
            pos: 0,
            format,
            path: Vec::new(),
        }
    }

    /// The current offset.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Bytes left.
    pub fn left(&self) -> usize {
        self.data.len() - self.pos
    }

    /// The whole input.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// Enters a field path component (`"meshes[3]"`) for error messages.
    ///
    /// Call [`Reader::pop`] when you leave the record. Returning early with `?`
    /// skips that call, so if you keep using the reader, later errors name the
    /// wrong record. Prefer [`Reader::within`], which always restores the path.
    pub fn push(&mut self, name: impl Into<String>) {
        self.path.push(name.into());
    }

    /// Leaves the innermost path component entered with [`Reader::push`].
    /// Does nothing if the path is empty.
    pub fn pop(&mut self) {
        self.path.pop();
    }

    /// Runs `f` under a nested field path, popping it on success or error.
    /// Propagates errors without rolling back the cursor.
    pub fn within<T>(
        &mut self,
        name: impl Into<String>,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.push(name);
        let r = f(self);
        self.pop();
        r
    }

    fn field(&self, name: &str) -> String {
        let mut s = self.path.join(".");
        if !name.is_empty() {
            if !s.is_empty() {
                s.push('.');
            }
            s.push_str(name);
        }
        s
    }

    /// An [`Error::Invalid`] for a field at `offset`.
    pub fn invalid(&self, name: &str, offset: usize, message: impl Into<String>) -> Error {
        Error::Invalid {
            format: self.format,
            field: self.field(name),
            offset,
            message: message.into(),
        }
    }

    /// Borrows the next `n` bytes directly from the input.
    /// Returns [`Error::Truncated`] without advancing if fewer remain.
    pub fn bytes(&mut self, name: &str, n: u64) -> Result<&'a [u8]> {
        if n > self.left() as u64 {
            return Err(Error::Truncated {
                format: self.format,
                field: self.field(name),
                offset: self.pos,
                need: n,
                left: self.left(),
            });
        }
        let s = &self.data[self.pos..self.pos + n as usize];
        self.pos += n as usize;
        Ok(s)
    }

    /// Borrows `count` × `size` bytes from the input.
    /// Returns [`Error::Invalid`] on multiplication overflow or [`Error::Truncated`] on short input.
    pub fn array(&mut self, name: &str, count: u64, size: u64) -> Result<&'a [u8]> {
        match count.checked_mul(size) {
            Some(n) => self.bytes(name, n),
            None => Err(self.invalid(name, self.pos, format!("{count} × {size} bytes overflows"))),
        }
    }

    /// Copies the next `N` bytes or returns [`Error::Truncated`].
    pub fn take<const N: usize>(&mut self, name: &str) -> Result<[u8; N]> {
        Ok(self.bytes(name, N as u64)?.try_into().unwrap())
    }

    /// A byte. Returns [`Error::Truncated`] on short input.
    pub fn u8(&mut self, name: &str) -> Result<u8> {
        Ok(self.take::<1>(name)?[0])
    }

    /// A NUL-terminated string's bytes (without the NUL), the NUL consumed.
    /// A missing terminator returns [`Error::Invalid`] without advancing. No UTF-8 validation is performed.
    pub fn cstr(&mut self, name: &str) -> Result<&'a [u8]> {
        let rest = &self.data[self.pos..];
        let Some(end) = rest.iter().position(|&b| b == 0) else {
            return Err(self.invalid(name, self.pos, "no NUL before the end of the input"));
        };
        self.pos += end + 1;
        Ok(&rest[..end])
    }

    /// A little-endian `u16`. Returns [`Error::Truncated`] on short input.
    pub fn u16(&mut self, name: &str) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(name)?))
    }

    /// A little-endian `u32`. Returns [`Error::Truncated`] on short input.
    pub fn u32(&mut self, name: &str) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(name)?))
    }

    /// A little-endian `u64`. Returns [`Error::Truncated`] on short input.
    pub fn u64(&mut self, name: &str) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(name)?))
    }

    /// A little-endian `f32`. Returns [`Error::Truncated`] on short input.
    pub fn f32(&mut self, name: &str) -> Result<f32> {
        Ok(f32::from_le_bytes(self.take(name)?))
    }

    /// `N` little-endian `f32`s. Returns [`Error::Truncated`] on short input.
    pub fn f32s<const N: usize>(&mut self, name: &str) -> Result<[f32; N]> {
        let b = self.bytes(name, 4 * N as u64)?;
        Ok(std::array::from_fn(|i| {
            f32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap())
        }))
    }

    /// Reads an unsigned 2-bit-length integer, 1 to 4
    /// bytes. The low two bits count the following bytes.
    /// On [`Error::Truncated`], any first byte already read remains consumed.
    pub fn uvar(&mut self, name: &str) -> Result<u32> {
        let first = self.u8(name)?;
        Ok(self.after(name, first, first & 3)? >> 2)
    }

    /// Reads a signed 2-bit-length integer: the lowest bit is the sign and the next two say how many bytes follow.
    /// On [`Error::Truncated`], any first byte already read remains consumed.
    pub fn svar(&mut self, name: &str) -> Result<i32> {
        let first = self.u8(name)?;
        let magnitude = (self.after(name, first, first >> 1 & 3)? >> 3) as i32;
        Ok(if first & 1 != 0 {
            -magnitude
        } else {
            magnitude
        })
    }

    /// The little-endian number that starts with `first` and has `extra` more bytes, at most 3.
    fn after(&mut self, name: &str, first: u8, extra: u8) -> Result<u32> {
        let mut bytes = [first, 0, 0, 0];
        bytes[1..=usize::from(extra)].copy_from_slice(self.bytes(name, extra.into())?);
        Ok(u32::from_le_bytes(bytes))
    }

    /// Reads a signature or returns [`Error::Truncated`]. A full-length mismatch
    /// consumes the signature and returns [`Error::Invalid`].
    pub fn magic(&mut self, expected: &[u8]) -> Result<()> {
        let at = self.pos;
        let got = self.bytes("magic", expected.len() as u64)?;
        if got != expected {
            return Err(self.invalid(
                "magic",
                at,
                format!(
                    "found \"{}\", expected \"{}\"",
                    got.escape_ascii(),
                    expected.escape_ascii()
                ),
            ));
        }
        Ok(())
    }

    /// Reads a little-endian `u32` count and checks it against the bytes left.
    ///
    /// Each item needs at least `min_item` bytes. A count that can't fit returns
    /// [`Error::Invalid`] after consuming the count. A zero minimum is treated
    /// as one. A short count field returns [`Error::Truncated`].
    ///
    /// Use [`Writer::len_u32`] to write the count.
    pub fn count(&mut self, name: &str, min_item: u64) -> Result<u32> {
        let at = self.pos;
        let n = self.u32(name)?;
        let min_item = min_item.max(1);
        if (n as u64).saturating_mul(min_item) > self.left() as u64 {
            return Err(self.invalid(
                name,
                at,
                format!(
                    "{n} items of at least {min_item} bytes don't fit in the {} bytes left",
                    self.left()
                ),
            ));
        }
        Ok(n)
    }

    /// Returns [`Error::Invalid`] if any bytes remain, naming the field
    /// `trailing data` at the offset of the first unread byte.
    pub fn finish(&self) -> Result<()> {
        if self.left() != 0 {
            return Err(self.invalid(
                "trailing data",
                self.pos,
                format!("{} bytes left over at the end", self.left()),
            ));
        }
        Ok(())
    }
}

/// A little-endian encoder into a `Vec<u8>`.
#[derive(Debug, Default)]
pub struct Writer {
    /// The bytes written so far.
    pub out: Vec<u8>,
}

impl Writer {
    /// An empty writer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty buffer with space for at least `capacity` bytes.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            out: Vec::with_capacity(capacity),
        }
    }

    /// Borrows all encoded bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.out
    }

    /// Consumes the writer and returns its buffer without copying.
    pub fn into_inner(self) -> Vec<u8> {
        self.out
    }

    /// Appends bytes.
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.out.extend_from_slice(b);
        self
    }

    /// Appends a byte.
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.bytes(&[v])
    }

    /// Appends the bytes verbatim and a NUL. Embedded NULs are preserved,
    /// so [`Reader::cstr`] will stop at the first one.
    pub fn cstr(&mut self, v: &[u8]) -> &mut Self {
        self.bytes(v).u8(0)
    }

    /// Appends a little-endian `u16`.
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }

    /// Appends a little-endian `u32`.
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }

    /// Appends a little-endian `u64`.
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }

    /// Writes the shortest unsigned encoding. Values above `2^30 - 1`
    /// return [`Error::Invalid`] without changing the buffer. The error
    /// carries the `format` and `field` names you pass.
    pub fn uvar(&mut self, format: &'static str, field: &str, value: u32) -> Result<&mut Self> {
        if value >= 1 << 30 {
            let message = format!("{value} exceeds the uvar maximum of {}", (1 << 30) - 1);
            return Err(self.invalid(format, field, message));
        }
        let extra = [6, 14, 22]
            .iter()
            .filter(|&&bits| value >> bits != 0)
            .count();
        Ok(self.bytes(&(value << 2 | extra as u32).to_le_bytes()[..=extra]))
    }

    /// Writes the shortest signed encoding. Magnitudes above `2^29 - 1`
    /// return [`Error::Invalid`] without changing the buffer. The error
    /// carries the `format` and `field` names you pass.
    pub fn svar(&mut self, format: &'static str, field: &str, value: i32) -> Result<&mut Self> {
        let magnitude = value.unsigned_abs();
        if magnitude >= 1 << 29 {
            let max = (1 << 29) - 1;
            let message = format!("{value} is outside the svar range of -{max} to {max}");
            return Err(self.invalid(format, field, message));
        }
        let extra = [5, 13, 21]
            .iter()
            .filter(|&&bits| magnitude >> bits != 0)
            .count();
        Ok(self.bytes(
            &(magnitude << 3 | (extra as u32) << 1 | u32::from(value < 0)).to_le_bytes()[..=extra],
        ))
    }

    fn invalid(&self, format: &'static str, field: &str, message: String) -> Error {
        Error::Invalid {
            format,
            field: field.into(),
            offset: self.out.len(),
            message,
        }
    }

    /// Appends a little-endian `f32`.
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }

    /// Appends little-endian `f32`s, without a count.
    pub fn f32s(&mut self, v: &[f32]) -> &mut Self {
        for x in v {
            self.f32(*x);
        }
        self
    }

    /// Appends a length as a little-endian `u32`, for [`Reader::count`] to read.
    ///
    /// A length above [`u32::MAX`] returns [`Error::Invalid`] without changing
    /// the buffer. The error carries the `format` and `field` names you pass.
    pub fn len_u32(&mut self, format: &'static str, field: &str, n: usize) -> Result<&mut Self> {
        let v = u32::try_from(n)
            .map_err(|_| self.invalid(format, field, format!("{n} doesn't fit in 32 bits")))?;
        Ok(self.u32(v))
    }
}

/// Borrowed or owned bytes, for payloads that may be edited after parsing.
pub type Bytes<'a> = Cow<'a, [u8]>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Wire examples: `10` is 4, `85 0a` is 673, `22 03` is 100 and `eb 04` is −157.
    #[test]
    fn variable_integers_match_wire_examples() {
        for (bytes, value) in [(&[0x10][..], 4), (&[0x85, 0x0a], 673)] {
            assert_eq!(Reader::new("test", bytes).uvar("x").unwrap(), value);
            let mut w = Writer::new();
            w.uvar("test", "x", value).unwrap();
            assert_eq!(&w.out[..], bytes);
        }
        for (bytes, value) in [(&[0x22, 0x03][..], 100), (&[0xeb, 0x04], -157)] {
            assert_eq!(Reader::new("test", bytes).svar("x").unwrap(), value);
            let mut w = Writer::new();
            w.svar("test", "x", value).unwrap();
            assert_eq!(&w.out[..], bytes);
        }
        assert!(
            Reader::new("test", &[0x85]).uvar("x").is_err(),
            "its second byte is missing"
        );
    }

    #[test]
    fn errors_name_the_field_and_offset() {
        let mut r = Reader::new("test", &[1, 0, 0, 0, 9]);
        assert_eq!(r.u32("a").unwrap(), 1);
        r.push("meshes[2]");
        let e = r.u32("vertex_count").unwrap_err();
        assert_eq!(
            e.to_string(),
            "test: meshes[2].vertex_count at 0x4 needs 4 bytes, but only 1 are left"
        );
        r.pop();
        assert!(r.count("n", 4).is_err());
    }
}
