# df-hashes

Compute the hashes and checksums that ForgeLight games use to name and verify
their assets. ForgeLight uses standard algorithms with small changes, so a
general-purpose hash crate can give you the wrong result.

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

The [crate guide](https://docs.rs/df-hashes/) shows which function to use for
each task.
