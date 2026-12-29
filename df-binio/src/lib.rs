#![doc = include_str!("guide.md")]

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
///
/// # Examples
///
/// ```
/// use df_binio::{Error, Reader};
///
/// let err = Reader::new("demo", &[1, 2]).u32("id").unwrap_err();
/// assert_eq!(err.to_string(), "demo: id at 0x0 needs 4 bytes, but only 2 are left");
///
/// match err {
///     Error::Truncated { need, left, .. } => assert_eq!((need, left), (4, 2)),
///     other => panic!("unexpected error: {other}"),
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A field runs past the end of the input.
    Truncated {
        /// The format being read (`"dme"`).
        format: &'static str,
        /// Field name prefixed by enclosing records from [`Reader::within`].
        field: String,
        /// Start of the failed read, possibly after a variable integer header.
        offset: usize,
        /// Number of bytes requested by the failed read.
        need: u64,
        /// Number of input bytes available at the reported offset.
        left: usize,
    },
    /// A field holds a value outside its permitted range or violates a format rule.
    Invalid {
        /// The format being read or written.
        format: &'static str,
        /// Field name prefixed by enclosing records from [`Reader::within`] or [`Writer::within`].
        field: String,
        /// Position of the invalid field in the input or output.
        offset: usize,
        /// Explanation of the violated format rule or encoding limit.
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated {
                format,
                field,
                offset,
                need,
                left,
            } => write!(
                f,
                "{format}: {field} at 0x{offset:x} needs {need} bytes, but only {left} are left"
            ),
            Error::Invalid {
                format,
                field,
                offset,
                message,
            } => write!(f, "{format}: {field} at 0x{offset:x}: {message}"),
        }
    }
}

impl std::error::Error for Error {}

/// The result of an operation that can fail with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// Reads little-endian fields from a byte slice.
///
/// A read that returns [`Error::Truncated`] leaves the cursor where it was,
/// except that [`Reader::uvar`] and [`Reader::svar`] keep the first byte once
/// they have read it. [`Reader::item_count`] and [`Reader::magic`] also advance past
/// a value they read in full and then reject with [`Error::Invalid`].
///
/// # Examples
///
/// ```
/// use df_binio::Reader;
///
/// let mut r = Reader::new("demo", &[42, 0, 0, 0, b'H', b'i', 0]);
/// assert_eq!(r.u32("id")?, 42);
/// assert_eq!(r.cstr("name")?, b"Hi");
/// r.finish()?;
/// # Ok::<(), df_binio::Error>(())
/// ```
pub struct Reader<'a> {
    data: &'a [u8],
    position: usize,
    format: &'static str,
    path: Vec<String>,
}

/// Shows the cursor state and input length, not the input bytes.
impl fmt::Debug for Reader<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader")
            .field("format", &self.format)
            .field("position", &self.position)
            .field("len", &self.data.len())
            .field("path", &self.path)
            .finish()
    }
}

impl<'a> Reader<'a> {
    /// Creates a reader at the start of `data`.
    ///
    /// `format` is a label for error messages, such as `"dme"`. It doesn't affect
    /// how the data is read.
    #[must_use]
    pub fn new(format: &'static str, data: &'a [u8]) -> Self {
        Reader {
            data,
            position: 0,
            format,
            path: Vec::new(),
        }
    }

    /// The offset of the next byte to read, from the start of the input.
    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }

    /// The number of bytes left to read.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.data.len() - self.position
    }

    /// The whole input, including bytes already read.
    #[must_use]
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// Reads a record with `f`, adding `name` to the field path of any error.
    ///
    /// Use this for nested or repeated records, so that an error says which one
    /// failed: `meshes[2].vertex_count` rather than `vertex_count`.
    ///
    /// If the record is a single value, pass an empty field name to the read
    /// inside `f`. Errors then name the record alone, as in `name_hashes[3]`.
    ///
    /// # Errors
    ///
    /// Returns any error from `f`. The path is restored, but the cursor stays
    /// after the last successful read.
    ///
    /// # Examples
    ///
    /// ```
    /// use df_binio::Reader;
    ///
    /// let mut r = Reader::new("demo", &[1, 2]);
    /// let err = r.within("meshes[0]", |r| r.u32("stride")).unwrap_err();
    /// assert_eq!(
    ///     err.to_string(),
    ///     "demo: meshes[0].stride at 0x0 needs 4 bytes, but only 2 are left"
    /// );
    /// ```
    pub fn within<T>(
        &mut self,
        name: impl Into<String>,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.path.push(name.into());
        let result = f(self);
        self.path.pop();
        result
    }

    /// Creates an [`Error::Invalid`] for a value your format doesn't allow.
    ///
    /// `name` is the field that holds the bad value, and `offset` is where that
    /// field starts. Reading a field moves the cursor past it, so save
    /// [`Reader::position`] before the read.
    ///
    /// # Examples
    ///
    /// ```
    /// use df_binio::Reader;
    ///
    /// let mut r = Reader::new("demo", &[7]);
    /// let at = r.position();
    /// let version = r.u8("version")?;
    /// let err = r.invalid("version", at, format!("{version}, expected 3"));
    /// assert_eq!(err.to_string(), "demo: version at 0x0: 7, expected 3");
    /// # Ok::<(), df_binio::Error>(())
    /// ```
    pub fn invalid(&self, name: &str, offset: usize, message: impl Into<String>) -> Error {
        Error::Invalid {
            format: self.format,
            field: field_path(&self.path, name),
            offset,
            message: message.into(),
        }
    }

    /// Borrows the next `n` bytes from the input.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn bytes(&mut self, name: &str, n: u64) -> Result<&'a [u8]> {
        if n > self.remaining() as u64 {
            return Err(Error::Truncated {
                format: self.format,
                field: field_path(&self.path, name),
                offset: self.position,
                need: n,
                left: self.remaining(),
            });
        }
        let start = self.position;
        self.position += n as usize;
        Ok(&self.data[start..self.position])
    }

    /// Borrows a block of `count` items that are `size` bytes each.
    ///
    /// Use this for same-sized items such as vertices, when the input gives their
    /// count or size. It returns their raw bytes without copying or decoding them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] if the multiplication overflows, or
    /// [`Error::Truncated`] if too few bytes remain. Neither advances.
    ///
    /// # Examples
    ///
    /// ```
    /// use df_binio::Reader;
    ///
    /// let data = [
    ///     10, 11, 12, // first vertex
    ///     20, 21, 22, // second vertex
    ///     99,         // flags, a separate field
    /// ];
    /// let mut r = Reader::new("demo", &data);
    ///
    /// // Two vertices of three bytes each.
    /// let vertices = r.array("vertices", 2, 3)?;
    /// assert_eq!(vertices, &data[..6]);
    /// assert_eq!(r.u8("flags")?, 99);
    /// # Ok::<(), df_binio::Error>(())
    /// ```
    pub fn array(&mut self, name: &str, count: u64, size: u64) -> Result<&'a [u8]> {
        match count.checked_mul(size) {
            Some(n) => self.bytes(name, n),
            None => Err(self.invalid(
                name,
                self.position,
                format!("{count} × {size} bytes overflows"),
            )),
        }
    }

    /// Copies the next `N` bytes into an array.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn byte_array<const N: usize>(&mut self, name: &str) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(name, N as u64)?);
        Ok(out)
    }

    /// Reads a byte.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn u8(&mut self, name: &str) -> Result<u8> {
        Ok(u8::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a signed byte.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn i8(&mut self, name: &str) -> Result<i8> {
        Ok(i8::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `u16`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn u16(&mut self, name: &str) -> Result<u16> {
        Ok(u16::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `i16`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn i16(&mut self, name: &str) -> Result<i16> {
        Ok(i16::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `u32`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn u32(&mut self, name: &str) -> Result<u32> {
        Ok(u32::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `i32`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn i32(&mut self, name: &str) -> Result<i32> {
        Ok(i32::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `u64`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn u64(&mut self, name: &str) -> Result<u64> {
        Ok(u64::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `i64`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn i64(&mut self, name: &str) -> Result<i64> {
        Ok(i64::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `f32`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn f32(&mut self, name: &str) -> Result<f32> {
        Ok(f32::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads a little-endian `f64`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn f64(&mut self, name: &str) -> Result<f64> {
        Ok(f64::from_le_bytes(self.byte_array(name)?))
    }

    /// Reads `N` little-endian `f32`s.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain.
    pub fn f32s<const N: usize>(&mut self, name: &str) -> Result<[f32; N]> {
        let bytes = self.array(name, N as u64, 4)?;
        Ok(std::array::from_fn(|i| {
            let at = 4 * i;
            f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        }))
    }

    /// Borrows the bytes of a NUL-terminated string, without the NUL.
    ///
    /// Advances past the NUL. The bytes aren't checked for valid UTF-8.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] without advancing if there is no NUL.
    pub fn cstr(&mut self, name: &str) -> Result<&'a [u8]> {
        let rest = &self.data[self.position..];
        let Some(end) = rest.iter().position(|&b| b == 0) else {
            return Err(self.invalid(name, self.position, "no NUL before the end of the input"));
        };
        self.position += end + 1;
        Ok(&rest[..end])
    }

    /// Reads an unsigned ForgeLight variable-length integer.
    ///
    /// It takes one to four bytes. See [the encoding](crate#how-the-integers-are-encoded).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] if too few bytes remain. If the first byte
    /// was read, it stays consumed.
    pub fn uvar(&mut self, name: &str) -> Result<u32> {
        let first = self.u8(name)?;
        Ok(self.after(name, first, first & 3)? >> 2)
    }

    /// Reads a signed ForgeLight variable-length integer.
    ///
    /// It takes one to four bytes. See [the encoding](crate#how-the-integers-are-encoded).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] if too few bytes remain. If the first byte
    /// was read, it stays consumed.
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

    /// Reads a signature and checks that it matches `expected`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if too few bytes remain, or
    /// [`Error::Invalid`] after consuming a signature that doesn't match.
    ///
    /// # Examples
    ///
    /// ```
    /// use df_binio::Reader;
    ///
    /// let mut r = Reader::new("demo", b"DEMO");
    /// r.magic(b"DEMO")?;
    ///
    /// let err = Reader::new("demo", b"JUNK").magic(b"DEMO").unwrap_err();
    /// assert_eq!(err.to_string(), r#"demo: magic at 0x0: found "JUNK", expected "DEMO""#);
    /// # Ok::<(), df_binio::Error>(())
    /// ```
    pub fn magic(&mut self, expected: &[u8]) -> Result<()> {
        let at = self.position;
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

    /// Reads a little-endian `u32` item count and checks that the items can fit.
    ///
    /// The check compares the count with the bytes that remain after it.
    /// `min_item_size` is the fewest bytes one item can take. Zero is treated
    /// as one. Use [`Writer::item_count`] to write the count.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Truncated`] without advancing if the count itself is cut
    /// short, or [`Error::Invalid`] after consuming a count that can't fit.
    ///
    /// # Examples
    ///
    /// ```
    /// use df_binio::Reader;
    ///
    /// let mut data = [
    ///     2, 0, 0, 0, // ID count, a `u32`
    ///     10, 0,      // first ID, a `u16`
    ///     20, 0,      // second ID
    /// ];
    /// let mut r = Reader::new("demo", &data);
    /// let mut ids = Vec::new();
    /// for _ in 0..r.item_count("id_count", 2)? {
    ///     ids.push(r.u16("id")?);
    /// }
    /// assert_eq!(ids, [10, 20]);
    ///
    /// data[0] = 255; // more IDs than the remaining four bytes can hold
    /// let mut r = Reader::new("demo", &data);
    /// assert!(r.item_count("id_count", 2).is_err());
    /// # Ok::<(), df_binio::Error>(())
    /// ```
    pub fn item_count(&mut self, name: &str, min_item_size: u64) -> Result<u32> {
        let at = self.position;
        let count = self.u32(name)?;
        let min_item_size = min_item_size.max(1);
        if u64::from(count).saturating_mul(min_item_size) > self.remaining() as u64 {
            return Err(self.invalid(
                name,
                at,
                format!(
                    "{count} items of at least {min_item_size} bytes don't fit in the {} bytes left",
                    self.remaining()
                ),
            ));
        }
        Ok(count)
    }

    /// Checks that all the input has been read.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] if any bytes remain, naming the field
    /// `trailing data` at the offset of the first unread byte.
    pub fn finish(&self) -> Result<()> {
        if self.remaining() != 0 {
            return Err(self.invalid(
                "trailing data",
                self.position,
                format!("{} bytes left over at the end", self.remaining()),
            ));
        }
        Ok(())
    }
}

/// Joins the enclosing records and `name` with dots, as in `meshes[2].vertex_count`.
/// An empty `name` gives the path of the enclosing record itself.
fn field_path(path: &[String], name: &str) -> String {
    let mut joined = path.join(".");
    if !name.is_empty() {
        if !joined.is_empty() {
            joined.push('.');
        }
        joined.push_str(name);
    }
    joined
}

/// Appends little-endian fields to a growable buffer.
///
/// Methods that append a field return the writer, so you can chain them. If one
/// fails, it leaves the buffer unchanged. [`Writer::within`] keeps whatever was
/// written before the error.
///
/// # Examples
///
/// ```
/// use df_binio::Writer;
///
/// let mut w = Writer::new("demo");
/// w.u32(42).cstr(b"Hi");
/// assert_eq!(w.into_inner(), [42, 0, 0, 0, b'H', b'i', 0]);
/// ```
#[derive(Debug)]
pub struct Writer {
    out: Vec<u8>,
    format: &'static str,
    path: Vec<String>,
}

impl Writer {
    /// Creates an empty writer.
    ///
    /// `format` is a label for error messages, such as `"dme"`. It doesn't affect
    /// how the data is written.
    #[must_use]
    pub fn new(format: &'static str) -> Self {
        Self::with_capacity(format, 0)
    }

    /// Creates an empty writer with space for at least `capacity` bytes.
    ///
    /// `format` is a label for error messages, as in [`Writer::new`].
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is above [`isize::MAX`].
    #[must_use]
    pub fn with_capacity(format: &'static str, capacity: usize) -> Self {
        Self {
            out: Vec::with_capacity(capacity),
            format,
            path: Vec::new(),
        }
    }

    /// Borrows the bytes written so far.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.out
    }

    /// Returns the bytes written, without copying them.
    #[must_use]
    pub fn into_inner(self) -> Vec<u8> {
        self.out
    }

    /// Writes a record with `f`, adding `name` to the field path of any error.
    ///
    /// Use this for nested or repeated records, so that an error says which one
    /// failed: `players[0].state` rather than `state`. `name` is only used in
    /// errors and isn't written to the output.
    ///
    /// # Errors
    ///
    /// Returns any error from `f`. The path is restored, but bytes that `f`
    /// already wrote stay in the buffer.
    ///
    /// # Examples
    ///
    /// ```
    /// use df_binio::Writer;
    ///
    /// let mut w = Writer::new("demo");
    /// let err = w
    ///     .within("players[0]", |w| {
    ///         w.uvar("state", u32::MAX)?;
    ///         Ok(())
    ///     })
    ///     .unwrap_err();
    /// assert_eq!(
    ///     err.to_string(),
    ///     "demo: players[0].state at 0x0: 4294967295 exceeds the uvar maximum of 1073741823"
    /// );
    /// ```
    pub fn within<T>(
        &mut self,
        name: impl Into<String>,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.path.push(name.into());
        let result = f(self);
        self.path.pop();
        result
    }

    /// Appends the bytes as they are, without a length.
    pub fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.out.extend_from_slice(bytes);
        self
    }

    /// Appends a byte.
    pub fn u8(&mut self, value: u8) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a signed byte.
    pub fn i8(&mut self, value: i8) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `u16`.
    pub fn u16(&mut self, value: u16) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `i16`.
    pub fn i16(&mut self, value: i16) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `u32`.
    pub fn u32(&mut self, value: u32) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `i32`.
    pub fn i32(&mut self, value: i32) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `u64`.
    pub fn u64(&mut self, value: u64) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `i64`.
    pub fn i64(&mut self, value: i64) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `f32`.
    pub fn f32(&mut self, value: f32) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends a little-endian `f64`.
    pub fn f64(&mut self, value: f64) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Appends little-endian `f32`s, without a count.
    pub fn f32s(&mut self, values: &[f32]) -> &mut Self {
        for &value in values {
            self.f32(value);
        }
        self
    }

    /// Appends the bytes and a NUL.
    ///
    /// Embedded NULs are kept, so [`Reader::cstr`] will stop at the first one.
    /// Use [`Self::try_cstr`] to reject embedded NULs.
    pub fn cstr(&mut self, bytes: &[u8]) -> &mut Self {
        self.bytes(bytes).u8(0)
    }

    /// Appends a single NUL-terminated byte string. Supply the bytes without
    /// the terminator. Empty strings and non-UTF-8 bytes are accepted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] at the field's starting offset without
    /// writing anything if `bytes` contains a NUL.
    pub fn try_cstr(&mut self, name: &str, bytes: &[u8]) -> Result<&mut Self> {
        if bytes.contains(&0) {
            return Err(self.invalid(name, "string contains a NUL byte".into()));
        }
        Ok(self.cstr(bytes))
    }

    /// Appends an unsigned ForgeLight variable-length integer.
    ///
    /// It takes the fewest bytes that fit. See [the encoding](crate#how-the-integers-are-encoded).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] if `value` is above `2^30 - 1`.
    pub fn uvar(&mut self, name: &str, value: u32) -> Result<&mut Self> {
        if value >= 1 << 30 {
            let message = format!("{value} exceeds the uvar maximum of {}", (1 << 30) - 1);
            return Err(self.invalid(name, message));
        }
        let extra = [6, 14, 22]
            .iter()
            .filter(|&&bits| value >> bits != 0)
            .count();
        Ok(self.bytes(&(value << 2 | extra as u32).to_le_bytes()[..=extra]))
    }

    /// Appends a signed ForgeLight variable-length integer.
    ///
    /// It takes the fewest bytes that fit. See [the encoding](crate#how-the-integers-are-encoded).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] if the magnitude of `value` is above `2^29 - 1`.
    pub fn svar(&mut self, name: &str, value: i32) -> Result<&mut Self> {
        let magnitude = value.unsigned_abs();
        if magnitude >= 1 << 29 {
            let max = (1 << 29) - 1;
            let message = format!("{value} is outside the svar range of -{max} to {max}");
            return Err(self.invalid(name, message));
        }
        let extra = [5, 13, 21]
            .iter()
            .filter(|&&bits| magnitude >> bits != 0)
            .count();
        Ok(self.bytes(
            &(magnitude << 3 | (extra as u32) << 1 | u32::from(value < 0)).to_le_bytes()[..=extra],
        ))
    }

    /// Appends an item count as a little-endian `u32`.
    ///
    /// Use [`Reader::item_count`] to read it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] if `count` is above [`u32::MAX`].
    ///
    /// # Examples
    ///
    /// ```
    /// use df_binio::Writer;
    ///
    /// let ids = [10, 20];
    /// let mut w = Writer::new("demo");
    /// w.item_count("id_count", ids.len())?;
    /// for id in ids {
    ///     w.u16(id);
    /// }
    /// assert_eq!(w.as_slice(), &[
    ///     2, 0, 0, 0, // ID count, a `u32`
    ///     10, 0,      // first ID, a `u16`
    ///     20, 0,      // second ID
    /// ]);
    /// # Ok::<(), df_binio::Error>(())
    /// ```
    pub fn item_count(&mut self, name: &str, count: usize) -> Result<&mut Self> {
        let count = u32::try_from(count)
            .map_err(|_| self.invalid(name, format!("{count} doesn't fit in 32 bits")))?;
        Ok(self.u32(count))
    }

    fn invalid(&self, name: &str, message: String) -> Error {
        Error::Invalid {
            format: self.format,
            field: field_path(&self.path, name),
            offset: self.out.len(),
            message,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wire examples: `10` is 4, `85 0a` is 673, `22 03` is 100 and `eb 04` is −157.
    #[test]
    fn variable_integers_match_wire_examples() {
        for (bytes, value) in [(&[0x10][..], 4), (&[0x85, 0x0a], 673)] {
            assert_eq!(Reader::new("test", bytes).uvar("x").unwrap(), value);
            let mut w = Writer::new("test");
            w.uvar("x", value).unwrap();
            assert_eq!(w.as_slice(), bytes);
        }
        for (bytes, value) in [(&[0x22, 0x03][..], 100), (&[0xeb, 0x04], -157)] {
            assert_eq!(Reader::new("test", bytes).svar("x").unwrap(), value);
            let mut w = Writer::new("test");
            w.svar("x", value).unwrap();
            assert_eq!(w.as_slice(), bytes);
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
        let e = r
            .within("meshes[2]", |r| r.u32("vertex_count"))
            .unwrap_err();
        assert_eq!(
            e.to_string(),
            "test: meshes[2].vertex_count at 0x4 needs 4 bytes, but only 1 are left"
        );
        assert!(r.item_count("n", 4).is_err());
    }
}
