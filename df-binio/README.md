# df-binio

Read and write little-endian binary data in memory, with errors that name the
field and byte offset. ForgeLight's variable-length integers are also supported.

When a mesh header declares 8,000 vertices at 32 bytes each, `df-binio` checks
that all 256,000 bytes are available and gives you a slice of the original
buffer. If the stream is short, the error identifies the mesh, the field
and the byte offset.

## When to use df-binio

For a few fixed-width numbers, Rust's `from_le_bytes` and `to_le_bytes`
or the `byteorder` crate handle endian conversion. Use `df-binio` when
several parsers would otherwise repeat the same checks and error handling.

| Parsing task | What `df-binio` handles |
| --- | --- |
| Load a model's vertex stream | `array` checks multiplication and bounds before borrowing the bytes. |
| Read a list of bones | `count` checks that the minimum size of all entries fits before you allocate. |
| Diagnose a malformed physics mesh or visibility volume | `within` adds the record index you supply to errors from nested reads. |
| Decode a zone position | `f32s::<3>` reads three little-endian floats into a fixed-size array. |
| Exchange movement updates | `uvar` and `svar` read and write ForgeLight's compact state and position fields. |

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
    let mut writer = Writer::new();
    writer.bytes(b"DEMO").u32(42).cstr(b"Example");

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

The reader borrows the name directly from the writer's buffer. Calling
`finish()` checks that the parser consumed the entire input.

## Locate malformed fields

Suppose the third mesh in a model starts with a four-byte version followed by
a four-byte vertex count. Only one byte of the count remains. Use `within`
to include the mesh index in any error raised while reading the record.

```rust
use df_binio::Reader;

fn main() {
    let data = [1, 0, 0, 0, 9];
    let mut reader = Reader::new("demo", &data);
    let error = reader
        .within("meshes[2]", |reader| {
            reader.u32("version")?;
            reader.u32("vertex_count")
        })
        .unwrap_err();

    println!("{error}");
}
```

```text
demo: meshes[2].vertex_count at 0x4 needs 4 bytes, but only 1 are left
```

The field path `meshes[2].vertex_count` identifies the third mesh's vertex
count. The offset `0x4` points to the start of the failed read, four bytes
from the beginning of the input slice. In this example, that's the byte `9`.
