# df-hashes

Reproduce ForgeLight identifiers and checksums for asset archives, materials,
textures and localization files. `df-hashes` handles ASCII uppercasing, Pack2
checksum byte order and signed Jenkins arithmetic without dependencies.

```toml
[dependencies]
df-hashes = "0.1"
```

```rust
use df_hashes::{pack2_name_hash, locale_hash};

// Find an asset in a Pack2 archive index.
assert_eq!(pack2_name_hash("Amerish.zone"), 0xd0c4_4057_384e_6d54);

// Look up the translation for string ID 318.
assert_eq!(locale_hash(318), 3_335_246_055);
```

See the [crate documentation](https://docs.rs/df-hashes/) for algorithm selection, checksum parameters and worked examples.
