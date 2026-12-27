#![doc = include_str!("guide.md")]

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

/// Builds a 256-entry table for a reflected CRC of up to 64 bits.
const fn reflected_table(poly: u64) -> [u64; 256] {
    let mut t = [0u64; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u64;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { (c >> 1) ^ poly } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

const fn narrow(t: [u64; 256]) -> [u32; 256] {
    let mut out = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        out[i] = t[i] as u32;
        i += 1;
    }
    out
}

/// The reflected CRC-64 polynomial pack2 uses (the "Jones" polynomial).
pub const CRC64_POLY: u64 = 0x95AC_9329_AC4B_C9B5;
/// The reflected CRC-32 (IEEE 802.3, zlib's) polynomial.
pub const CRC32_POLY: u32 = 0xEDB8_8320;
/// The reflected CRC-32C (Castagnoli) polynomial.
pub const CRC32C_POLY: u32 = 0x82F6_3B78;

static CRC64_TABLE: [u64; 256] = reflected_table(CRC64_POLY);
static CRC32_TABLE: [u32; 256] = narrow(reflected_table(CRC32_POLY as u64));
static CRC32C_TABLE: [u32; 256] = narrow(reflected_table(CRC32C_POLY as u64));

/// Computes the ForgeLight CRC-64 of bytes you have already prepared.
///
/// For Pack2 asset names, use [`pack2_name_hash`] to apply ASCII uppercasing.
/// This variant uses the Jones polynomial with an initial register and
/// final XOR of `0xFFFF_FFFF_FFFF_FFFF`.
#[must_use]
pub fn crc64(bytes: &[u8]) -> u64 {
    crc64_update(0, bytes)
}

/// Updates a [`crc64`] checksum with the next chunk of data.
///
/// Start with zero and pass each result unchanged into the next call.
/// The final result matches [`crc64`] on the concatenated chunks.
#[must_use]
pub fn crc64_update(crc: u64, bytes: &[u8]) -> u64 {
    let mut c = !crc;
    for &b in bytes {
        c = CRC64_TABLE[((c ^ u64::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

/// Computes the identifier used to find an asset in a Pack2 index.
///
/// Supply the archive name exactly as stored. Only ASCII letters are
/// uppercased before hashing with [`crc64`]. Whitespace, path separators
/// and non-ASCII characters are preserved.
///
/// Accepts a string or raw bytes. Pass names that aren't valid UTF-8 as bytes,
/// because a lossy conversion to a string changes the hash.
#[must_use]
pub fn pack2_name_hash(name: impl AsRef<[u8]>) -> u64 {
    let mut c = !0u64;
    for b in name.as_ref() {
        let b = b.to_ascii_uppercase();
        c = CRC64_TABLE[((c ^ u64::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

fn crc32_with(table: &[u32; 256], crc: u32, bytes: &[u8]) -> u32 {
    let mut c = !crc;
    for &b in bytes {
        c = table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

/// Computes the IEEE CRC-32 used by zlib and legacy `.pack` assets.
///
/// For Pack2 entries with bit 4 of `zipFlag` clear, pass the bytes as stored.
/// When bit 4 is set, use [`pack2_data_hash`].
#[must_use]
pub fn crc32(bytes: &[u8]) -> u32 {
    crc32_with(&CRC32_TABLE, 0, bytes)
}

/// Updates a [`crc32`] checksum with the next chunk of data.
///
/// Start with zero and pass each result unchanged into the next call.
/// The final result matches [`crc32`] on the concatenated chunks.
#[must_use]
pub fn crc32_update(crc: u32, bytes: &[u8]) -> u32 {
    crc32_with(&CRC32_TABLE, crc, bytes)
}

/// Computes CRC-32C (Castagnoli) with an initial register and final XOR of `0xFFFF_FFFF`.
///
/// Use [`pack2_data_hash`] to include the name hash for Pack2 entries with
/// bit 4 of `zipFlag` set.
#[must_use]
pub fn crc32c(bytes: &[u8]) -> u32 {
    crc32c_update(0, bytes)
}

/// Updates a [`crc32c`] checksum with the next chunk of data.
///
/// Start with zero and pass each result unchanged into the next call.
/// The final result matches [`crc32c`] on the concatenated chunks.
#[must_use]
pub fn crc32c_update(crc: u32, bytes: &[u8]) -> u32 {
    crc32_with(&CRC32C_TABLE, crc, bytes)
}

/// Computes the Pack2 `dataHash` for entries with bit 4 of `zipFlag` set (`0x10` or `0x11`).
///
/// Computes [`crc32c`] over the eight little-endian bytes of the name hash
/// followed by the bytes as stored in the archive. For compressed assets,
/// include the eight-byte compression prefix and complete zlib stream.
///
/// For entries with bit 4 clear (`0x00` or `0x01`), use [`crc32`] on the stored bytes alone.
#[must_use]
pub fn pack2_data_hash(name_hash: u64, stored: &[u8]) -> u32 {
    crc32c_update(crc32c(&name_hash.to_le_bytes()), stored)
}

/// Computes the case-sensitive identifier for material definitions and shader semantics.
///
/// ForgeLight's Jenkins one-at-a-time hash uses signed 32-bit wrapping
/// arithmetic and arithmetic right shifts. Implementations using unsigned
/// shifts can produce different results for the same bytes.
///
/// For DMAT texture names, use [`jenkins_oaat_upper`].
#[must_use]
pub fn jenkins_oaat(bytes: &[u8]) -> u32 {
    oaat(bytes.iter().copied())
}

fn oaat(bytes: impl Iterator<Item = u8>) -> u32 {
    let mut h: i32 = 0;
    for b in bytes {
        h = h.wrapping_add(i32::from(b));
        h = h.wrapping_add(h.wrapping_shl(10));
        h ^= h >> 6;
    }
    h = h.wrapping_add(h.wrapping_shl(3));
    h ^= h >> 11;
    h = h.wrapping_add(h.wrapping_shl(15));
    h as u32
}

/// Computes a DMAT texture identifier by uppercasing ASCII letters before [`jenkins_oaat`].
///
/// Accepts a string or raw bytes, like [`pack2_name_hash`].
#[must_use]
pub fn jenkins_oaat_upper(name: impl AsRef<[u8]>) -> u32 {
    oaat(name.as_ref().iter().map(|b| b.to_ascii_uppercase()))
}

/// Hashes raw bytes with Bob Jenkins' lookup2 (`hash()` in `lookup2.c`, 1996) and seed zero.
///
/// For numeric string IDs, use [`locale_hash`] to construct the locale key input.
#[must_use]
pub fn jenkins_lookup2(bytes: &[u8]) -> u32 {
    fn mix(mut a: u32, mut b: u32, mut c: u32) -> (u32, u32, u32) {
        a = a.wrapping_sub(b).wrapping_sub(c) ^ (c >> 13);
        b = b.wrapping_sub(c).wrapping_sub(a) ^ (a << 8);
        c = c.wrapping_sub(a).wrapping_sub(b) ^ (b >> 13);
        a = a.wrapping_sub(b).wrapping_sub(c) ^ (c >> 12);
        b = b.wrapping_sub(c).wrapping_sub(a) ^ (a << 16);
        c = c.wrapping_sub(a).wrapping_sub(b) ^ (b >> 5);
        a = a.wrapping_sub(b).wrapping_sub(c) ^ (c >> 3);
        b = b.wrapping_sub(c).wrapping_sub(a) ^ (a << 10);
        c = c.wrapping_sub(a).wrapping_sub(b) ^ (b >> 15);
        (a, b, c)
    }
    let word = |k: &[u8]| u32::from_le_bytes([k[0], k[1], k[2], k[3]]);
    let (mut a, mut b, mut c) = (0x9e37_79b9_u32, 0x9e37_79b9_u32, 0_u32);
    let mut chunks = bytes.chunks_exact(12);
    for k in &mut chunks {
        a = a.wrapping_add(word(&k[0..4]));
        b = b.wrapping_add(word(&k[4..8]));
        c = c.wrapping_add(word(&k[8..12]));
        (a, b, c) = mix(a, b, c);
    }
    c = c.wrapping_add(bytes.len() as u32);
    for (i, &x) in chunks.remainder().iter().enumerate() {
        let x = u32::from(x);
        match i {
            0..4 => a = a.wrapping_add(x << (8 * i)),
            4..8 => b = b.wrapping_add(x << (8 * (i - 4))),
            // The low byte of c holds the length, so the key's bytes 8–10 go one byte up.
            _ => c = c.wrapping_add(x << (8 * (i - 7))),
        }
    }
    mix(a, b, c).2
}

/// Computes the lookup key for a localized string's numeric ID.
///
/// For example, ID `318` is hashed as the ASCII bytes of `Global.Text.318`
/// using [`jenkins_lookup2`] with seed zero.
#[must_use]
pub fn locale_hash(id: u32) -> u32 {
    jenkins_lookup2(format!("Global.Text.{id}").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_check_values() {
        // The catalogue check values over b"123456789".
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
        // The pack2 CRC-64 is not a catalogued variant (CRC-64/REDIS has the same polynomial but init 0 and no
        // xor-out), so this check value was computed with a Python reference implementation.
        assert_eq!(crc64(b"123456789"), 0x3558_e8e9_79f6_0d7e);
        assert_eq!(pack2_name_hash("Amerish.zone"), 0xd0c4_4057_384e_6d54);
    }

    #[test]
    fn locale_hash_check_values() {
        // Mandible's tests (Mandible.Tests/UtilTests/JenkinsTests.cs): the Flash's and the Sunderer's names.
        assert_eq!(jenkins_lookup2(b"Global.Text.300"), 2_606_834_234);
        assert_eq!(locale_hash(318), 3_335_246_055);
    }

    #[test]
    fn namelist_hash_reference() {
        // The {NAMELIST} asset has hash 4137cc65bd97fd30.
        assert_eq!(pack2_name_hash("{NAMELIST}"), 0x4137_cc65_bd97_fd30);
        assert_eq!(pack2_name_hash("{namelist}"), 0x4137_cc65_bd97_fd30);
    }

    #[test]
    fn table_entry_reference() {
        assert_eq!(CRC64_TABLE[1], 0x7AD8_70C8_3035_8979);
    }

    #[test]
    fn jenkins_vectors_reference() {
        assert_eq!(jenkins_oaat(b"AOEnable"), 0x658D_4146);
        assert_eq!(jenkins_oaat(b"Add"), 0xB632_3FD2);
    }

    #[test]
    fn updates_compose() {
        let (a, b) = (b"Amerish_x64_0", b".pack2");
        assert_eq!(crc64_update(crc64(a), b), crc64(b"Amerish_x64_0.pack2"));
        assert_eq!(crc32_update(crc32(a), b), crc32(b"Amerish_x64_0.pack2"));
        assert_eq!(crc32c_update(crc32c(a), b), crc32c(b"Amerish_x64_0.pack2"));
    }
}
