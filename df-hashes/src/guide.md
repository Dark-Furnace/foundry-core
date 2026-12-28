Compute the hashes and checksums that ForgeLight games use to name and verify
their assets.

ForgeLight uses standard algorithms with small changes, so a general-purpose hash
crate can give you the wrong result. It uppercases some names, includes the name
hash in some archive checksums and uses signed arithmetic in one of its Jenkins
hashes. These functions handle those details for you.

# Choose a function

| Task | Function | Input |
| --- | --- | --- |
| Find an asset in a Pack2 index | [`pack2_name_hash`] | Asset name |
| Verify Pack2 data with flags `0x00` or `0x01` | [`crc32`] | Stored bytes |
| Verify Pack2 data with flags `0x10` or `0x11` | [`pack2_data_hash`] | Name hash and stored bytes |
| Verify a legacy `.pack` asset | [`crc32`] | Asset data |
| Find a material definition or shader parameter | [`jenkins_oaat`] | Name, case-sensitive |
| Find a DMAT texture | [`jenkins_oaat_upper`] | Texture name |
| Look up a localized string | [`locale_hash`] | Numeric string ID |
| Compute a plain lookup2 hash | [`jenkins_lookup2`] | Key, case-sensitive |

# Find an asset by name

A Pack2 index lists assets by the hash of their name. Case doesn't matter, but
spaces and path separators do.

```rust
use df_hashes::pack2_name_hash;

let hash = pack2_name_hash("Amerish.zone");
assert_eq!(hash, 0xd0c4_4057_384e_6d54);
assert_eq!(hash, pack2_name_hash("AMERISH.ZONE"));
```

Pass names as bytes if they might not be valid UTF-8.

# Verify an asset's contents

Each Pack2 entry has a `zipFlag` that tells you how its `dataHash` was computed.

| `zipFlag` | Compressed | Function |
| --- | --- | --- |
| `0x00` | No | [`crc32`] |
| `0x01` | Yes | [`crc32`] |
| `0x10` | No | [`pack2_data_hash`] |
| `0x11` | Yes | [`pack2_data_hash`] |

```rust
use df_hashes::{crc32, pack2_data_hash};

fn is_intact(zip_flag: u32, name_hash: u64, data_hash: u32, stored: &[u8]) -> bool {
    let actual = if zip_flag & 0x10 != 0 {
        pack2_data_hash(name_hash, stored)
    } else {
        crc32(stored)
    };
    actual == data_hash
}

assert!(is_intact(0x10, 0xd0c4_4057_384e_6d54, 0xc23e_905c, b"example"));
```

Pass the bytes exactly as the archive stores them. For a compressed entry, that
means before decompression and including the eight-byte prefix.

When you write a compressed entry, hash the bytes you store. To match the game's own
files byte for byte, compress with classic zlib at level 9. `zlib-ng`, `zlib-rs` and
`miniz_oxide` often produce different bytes.

## Verify a large asset in chunks

Use [`crc32_update`] or [`crc32c_update`] to avoid loading the whole asset. Start
at zero and pass each result to the next call. For flags `0x10` and `0x11`, use
[`crc32c_update`] and start with the name hash.

```rust
use df_hashes::{crc32c_update, pack2_data_hash};

let name_hash: u64 = 0xd0c4_4057_384e_6d54;
let stored = b"example";

let mut checksum = crc32c_update(0, &name_hash.to_le_bytes());
for chunk in stored.chunks(4) {
    checksum = crc32c_update(checksum, chunk);
}
assert_eq!(checksum, pack2_data_hash(name_hash, stored));
```

# Find materials and textures

Material definitions and shader parameters are case-sensitive. DMAT texture names
aren't, so they have their own function.

```rust
use df_hashes::{jenkins_oaat, jenkins_oaat_upper};

assert_eq!(jenkins_oaat("AOEnable"), 0x658d_4146);
assert_ne!(jenkins_oaat("AOEnable"), jenkins_oaat("AOENABLE"));
assert_eq!(jenkins_oaat_upper("wood.dds"), jenkins_oaat_upper("WOOD.DDS"));
```

# Look up localized strings

Game data refers to displayed text, such as a vehicle's name, by a numeric string
ID. The text itself is in a locale file for each language, stored under a hash of
that ID. Use [`locale_hash`] to get the hash, then find the entry that starts with it.

```rust
use df_hashes::locale_hash;

// String 318 is the name of the Sunderer, a PlanetSide 2 vehicle.
assert_eq!(locale_hash(318), 3_335_246_055);
```

# Write your own implementation

You only need this to reproduce the hashes in another language.

- **Name hash:** uppercase only the ASCII letters, then compute the CRC-64 below.
- **Pack2 data hash:** compute CRC-32C over the name hash as eight little-endian
  bytes, followed by the stored bytes.
- **`jenkins_oaat`:** add each byte as a value from 0 to 255, using wrapping signed
  32-bit arithmetic. Right shifts must keep the sign.
- **Locale hash:** to get the locale file key for string ID 318, compute Bob Jenkins'
  lookup2 with seed zero over the text `Global.Text.318`. Don't add leading zeros
  or a terminator.

All three CRCs process the lowest bit first, start with every bit set and invert
the result. The check value is the hash of the ASCII text `123456789`.

| CRC | Reflected polynomial | Check value |
| --- | --- | --- |
| CRC-32 (IEEE, same as zlib) | `0xEDB88320` | `0xCBF43926` |
| CRC-32C (Castagnoli) | `0x82F63B78` | `0xE3069283` |
| CRC-64 (Jones polynomial) | `0x95AC9329AC4BC9B5` | `0x3558E8E979F60D7E` |
