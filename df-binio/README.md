# df-binio

A small reader and writer for ForgeLight and other little-endian formats, with
errors that name the field and byte offset.

When a parser misreads one field, everything after it is wrong too, and the
failure often shows up much later. `df-binio` checks every read and reports the
format, field and offset where it failed.

```text
demo: meshes[1].index_size at 0xc: 3, expected 2 or 4
```

## When to use df-binio

For a few fixed-width numbers, Rust's `from_le_bytes` and `to_le_bytes`
or the `byteorder` crate handle endian conversion. Use `df-binio` when
several parsers would otherwise repeat the same checks and error handling.

| To read | Use |
| --- | --- |
| A block of same-sized items, such as vertices | `array` makes sure there's enough data, then returns it without copying. |
| A list that starts with its length | `item_count` makes sure the list could fit in the remaining data, given its smallest possible item. |
| Nested records | `within` adds the record's name to any error inside it. |
| Vectors and matrices | `f32s` reads a fixed number of floats into an array. |
| ForgeLight's variable-length integers | `uvar` and `svar` read and write them. |

You still define the field order, supported versions and application limits.
The [crate guide](https://docs.rs/df-binio/) shows how to combine these
operations in a parser.

## Installation

Add the crate to your project's `Cargo.toml`.

```toml
[dependencies]
df-binio = "0.1"
```

## Write and read a record

Suppose a record starts with a four-byte signature followed by an ID and a name.

| Offset | Field | Encoding |
| --- | --- | --- |
| `0x00` | Signature | Four ASCII bytes |
| `0x04` | ID | Little-endian `u32` |
| `0x08` | Name | NUL-terminated byte string |

```rust
use df_binio::{Reader, Writer};

fn main() -> df_binio::Result<()> {
    let mut writer = Writer::new("demo");
    writer.bytes(b"DEMO").u32(42).try_cstr("name", b"Example")?;

    let mut reader = Reader::new("demo", writer.as_slice());
    reader.magic(b"DEMO")?;
    let id = reader.u32("id")?;
    let name = reader.cstr("name")?;
    reader.finish()?;

    assert_eq!(id, 42);
    assert_eq!(name, b"Example");
    Ok(())
}
```

`try_cstr` rejects embedded NULs before writing the field. Use `cstr` if you
want to preserve them. `finish()` returns an error if any data is left unread.

## Locate malformed fields

Suppose a file holds a list of meshes, and each one stores the size of its
indices in bytes, then how many there are. Use `within` to name the mesh in any
error raised while reading it, and `invalid` to report a value the format
doesn't allow.

```rust
use df_binio::{Reader, Result};

struct Mesh {
    index_size: u32,
    index_count: u32,
}

fn read_meshes(data: &[u8]) -> Result<Vec<Mesh>> {
    let mut reader = Reader::new("demo", data);
    let mut meshes = Vec::new();
    for i in 0..reader.item_count("mesh_count", 8)? {
        // The name is only used in error messages.
        let mesh = reader.within(format!("meshes[{i}]"), |reader| {
            let at = reader.position();
            let index_size = reader.u32("index_size")?;
            if index_size != 2 && index_size != 4 {
                let message = format!("{index_size}, expected 2 or 4");
                return Err(reader.invalid("index_size", at, message));
            }
            let index_count = reader.u32("index_count")?;
            Ok(Mesh { index_size, index_count })
        })?;
        meshes.push(mesh);
    }
    reader.finish()?;
    Ok(meshes)
}

fn main() {
    let data = [
        2, 0, 0, 0,              // mesh count
        2, 0, 0, 0, 6, 0, 0, 0,  // first mesh
        3, 0, 0, 0, 9, 0, 0, 0,  // second mesh, with a bad index size
    ];
    match read_meshes(&data) {
        Ok(meshes) => {
            for mesh in meshes {
                println!("{} indices of {} bytes", mesh.index_count, mesh.index_size);
            }
        }
        Err(error) => {
            assert_eq!(error.to_string(),
                "demo: meshes[1].index_size at 0xc: 3, expected 2 or 4");
            println!("{error}");
        }
    }
}
```

`meshes[1]` is the second mesh, and `0xc` is the offset of the bad value.
