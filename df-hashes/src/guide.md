Reproduce ForgeLight asset identifiers and checksums in Rust without dependencies.

An **identifier** lets you find a record by name or numeric ID. A **checksum**
lets you check stored data for accidental corruption. Neither authenticates data.

Matching the algorithm alone can still give you the wrong result. ForgeLight
uppercases some names, includes the name hash in some archive checksums, and
uses signed arithmetic for certain Jenkins hashes. The format-specific helpers
handle these conventions once you select the field and supply its input.

# Choose a function

| Task | Function | Input |
| --- | --- | --- |
| Verify a legacy `.pack` asset | [`crc32`] | Asset data |
| Find an asset in a Pack2 index | [`pack2_name_hash`] | Archive asset name |
| Verify Pack2 data with flags `0x00` or `0x01` | [`crc32`] | Stored bytes |
| Verify Pack2 data with flags `0x10` or `0x11` | [`pack2_data_hash`] | Name hash and stored bytes |
| Resolve a material definition or shader semantic | [`jenkins_oaat`] | Case-sensitive bytes |
| Resolve a DMAT texture reference | [`jenkins_oaat_upper`] | Texture name |
| Look up a localized string | [`locale_hash`] | Numeric string ID |

# Find an asset by name

Compute the name hash and compare it with the identifiers in the Pack2 index.
[`pack2_name_hash`] uppercases ASCII letters before applying [`crc64`] to the
name's bytes. It preserves whitespace, separators and non-ASCII characters.

```rust
use df_hashes::pack2_name_hash;

let id = pack2_name_hash("Amerish.zone");
assert_eq!(id, 0xd0c4_4057_384e_6d54);
assert_eq!(id, pack2_name_hash("AMERISH.ZONE"));
assert_ne!(id, pack2_name_hash("Amerish.zone "));
assert_ne!(
    pack2_name_hash("textures/wood.dds"),
    pack2_name_hash(r"textures\wood.dds"),
);
```

Keep the archive name separate from the local extraction path. Converting
separators to match the host filesystem can change the identifier.

If you read the name from a file, pass its bytes directly. Converting a name
that isn't valid UTF-8 with [`String::from_utf8_lossy`] replaces bytes and
changes the identifier. [`jenkins_oaat_upper`] also accepts bytes.

```rust
use df_hashes::pack2_name_hash;

let name = b"caf\xe9.dds"; // Latin-1, not valid UTF-8
assert_ne!(
    pack2_name_hash(name),
    pack2_name_hash(String::from_utf8_lossy(name).as_ref()),
);
```

# Verify an asset's contents

Read the entry's `zipFlag` before comparing its `dataHash`. Bit 0 indicates
compression. Bit 4 selects the checksum calculation independently.

| `zipFlag` | Compressed | Checksum | Input in order |
| --- | --- | --- | --- |
| `0x00` | No | CRC-32 | Payload |
| `0x01` | Yes | CRC-32 | Compression prefix, zlib stream |
| `0x10` | No | CRC-32C | Name hash, payload |
| `0x11` | Yes | CRC-32C | Name hash, compression prefix, zlib stream |

Verify compressed entries before decompression. Include the entire eight-byte
prefix containing the magic and decompressed length.

For this example, suppose an entry stores the bytes `example` and its index
lists `0xc23e905c` as the expected checksum.

```rust
use df_hashes::{crc32, pack2_data_hash, pack2_name_hash};

let name_hash = pack2_name_hash("Amerish.zone");
let stored = b"example";
let zip_flag = 0x10;
let expected = 0xc23e_905c;

let actual = if zip_flag & 0x10 != 0 {
    pack2_data_hash(name_hash, stored)
} else {
    crc32(stored)
};
assert_eq!(actual, expected);
```

## Check the byte order

For this entry, [`pack2_data_hash`] feeds the eight bytes of the name hash
`0xd0c44057384e6d54` into CRC-32C in little-endian order, then the stored data.

```text
54 6d 4e 38 57 40 c4 d0   65 78 61 6d 70 6c 65
|      name hash      |   |     "example"    |
```

You can verify the calculation directly with [`crc32c`].

```rust
use df_hashes::crc32c;

let input = [
    0x54, 0x6d, 0x4e, 0x38, 0x57, 0x40, 0xc4, 0xd0,
    0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65,
];
assert_eq!(crc32c(&input), 0xc23e_905c);
```

# Process large assets incrementally

To verify an asset with a fixed-size read buffer, update the checksum after
each read using only the bytes returned. Start at zero and pass each result
unchanged to the next call. Here four-byte chunks simulate successive reads.

```rust
use df_hashes::{crc32, crc32_update};

let data = b"123456789";
let mut checksum = 0;
for chunk in data.chunks(4) {
    checksum = crc32_update(checksum, chunk);
}
assert_eq!(checksum, crc32(data));
assert_eq!(checksum, 0xcbf4_3926);
```

For Pack2 entries with bit 4 set, feed the name hash into [`crc32c_update`]
once before processing the stored bytes.

```rust
use df_hashes::{crc32c_update, pack2_data_hash, pack2_name_hash};

let name = pack2_name_hash("Amerish.zone");
let stored = b"example";
let mut checksum = crc32c_update(0, &name.to_le_bytes());
for chunk in stored.chunks(4) {
    checksum = crc32c_update(checksum, chunk);
}
assert_eq!(checksum, pack2_data_hash(name, stored));
```

# Resolve material and texture references

Preserve the case of material definition names and shader parameter semantics.
For DMAT texture names, use the helper that uppercases ASCII letters.

```rust
use df_hashes::{jenkins_oaat, jenkins_oaat_upper};

assert_eq!(jenkins_oaat(b"AOEnable"), 0x658d_4146);
assert_ne!(jenkins_oaat(b"AOEnable"), jenkins_oaat(b"AOENABLE"));
assert_eq!(jenkins_oaat_upper("wood.dds"), jenkins_oaat_upper("WOOD.DDS"));
```

When comparing Jenkins one-at-a-time implementations, check how they shift
negative values. ForgeLight adds each byte as a nonnegative integer, uses
wrapping signed 32-bit arithmetic and arithmetic right shifts, then returns
the resulting bits as a `u32`. Unsigned shifts can change the identifier.

# Look up localized strings

Use [`locale_hash`] to turn a numeric string ID into a locale lookup key.
For ID 318, [`jenkins_lookup2`] hashes the ASCII bytes of `Global.Text.318`
with seed zero. The decimal ID has no leading zeros or trailing terminator.

```rust
use df_hashes::{jenkins_lookup2, locale_hash};

let key = locale_hash(318);
assert_eq!(key, 3_335_246_055);
assert_eq!(key, jenkins_lookup2(b"Global.Text.318"));
assert_ne!(key, jenkins_lookup2(b"Global.Text.0318"));
assert_ne!(key, jenkins_lookup2(&318u32.to_le_bytes()));
```

# Diagnose a hash mismatch

| Symptom | What to check |
| --- | --- |
| Pack2 name lookup fails | Compare whitespace and separators with the archive name. |
| Only compressed entries fail | Include the eight-byte prefix and the original zlib stream. |
| Only `0x10` and `0x11` fail | Start CRC-32C with the little-endian name hash bytes. |
| Chunked results differ | Start at zero and carry the previous result forward unchanged. |
| Shader identifiers differ | Preserve case and check signed right shifts. |
| Texture identifiers differ | Uppercase ASCII letters only. |
| Locale keys differ | Check the `Global.Text.` prefix and decimal ID formatting. |
| CRC-64 differs across implementations | Compare the parameters and check value below. |

# Verify another implementation

First hash the ASCII bytes of `123456789` without a terminator. If the check
value matches, compare the exact bytes being fed into each implementation
for the failing asset.

All three CRCs process bytes least significant bit first, initialize the
register with all bits set and complement the final register. The ForgeLight
CRC-64 uses the Jones polynomial with these settings.

| Function | Reflected polynomial | Check value |
| --- | --- | --- |
| [`crc32`] (IEEE) | `0xEDB88320` | `0xCBF43926` |
| [`crc32c`] (Castagnoli) | `0x82F63B78` | `0xE3069283` |
| [`crc64`] | `0x95AC9329AC4BC9B5` | `0x3558E8E979F60D7E` |
