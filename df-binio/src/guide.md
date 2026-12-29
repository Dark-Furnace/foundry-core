A small reader and writer for ForgeLight and other little-endian formats, with
errors that name the field and byte offset.

This crate works on data in memory and supports ForgeLight's variable-length
integers.

Use this crate to write a parser by hand, when what you read next depends on
what you've already read. If a struct definition can describe your format, a
derive-based crate such as `binrw` or `deku` may need less code. For a few
fixed-width numbers, [`u32::from_le_bytes`] is enough.

# Parse a model

This example is based on version 3 of ForgeLight's DME model format, cut down to
its vertex data. Each mesh stores its stride (bytes per vertex), its vertex count
and then the vertices.

```rust
use df_binio::{Reader, Result};

#[derive(Debug)]
struct Mesh<'a> {
    stride: u32,
    vertices: &'a [u8],
}

fn read_model(data: &[u8]) -> Result<Vec<Mesh<'_>>> {
    let mut r = Reader::new("dme", data);
    r.magic(b"DMOD")?;
    let at = r.position();
    let version = r.u32("version")?;
    if version != 3 {
        return Err(r.invalid("version", at, format!("{version}, expected 3")));
    }

    let mut meshes = Vec::new();
    for i in 0..r.item_count("mesh_count", 8)? {
        // The name is only used in error messages.
        let mesh = r.within(format!("meshes[{i}]"), |r| {
            let at = r.position();
            let stride = r.u32("stride")?;
            if stride == 0 {
                return Err(r.invalid("stride", at, "stride must be nonzero"));
            }
            let vertex_count = r.u32("vertex_count")?;
            let vertices = r.array("vertices", vertex_count.into(), stride.into())?;
            Ok(Mesh { stride, vertices })
        })?;
        meshes.push(mesh);
    }
    r.finish()?;
    Ok(meshes)
}

let mut data = [
    b'D', b'M', b'O', b'D',
    3, 0, 0, 0,                             // version
    1, 0, 0, 0,                             // mesh count
    4, 0, 0, 0,                             // stride
    3, 0, 0, 0,                             // vertex count
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,  // three vertices
];
let meshes = read_model(&data)?;
assert_eq!(meshes[0].stride, 4);
assert_eq!(meshes[0].vertices, &data[20..]);

// A zero stride would make any vertex count appear to fit.
let mut empty = data[..20].to_vec();
empty[12] = 0;
let err = read_model(&empty).unwrap_err();
assert_eq!(err.to_string(),
    "dme: meshes[0].stride at 0xc: stride must be nonzero");

data[12] = 40; // a stride that's too large
let err = read_model(&data).unwrap_err();
assert_eq!(err.to_string(),
    "dme: meshes[0].vertices at 0x14 needs 120 bytes, but only 12 are left");
# Ok::<(), df_binio::Error>(())
```

- [`Reader::item_count`] checks that the remaining bytes can hold that many items
  of the minimum size you pass. Without it, a parser that has lost its place could
  read garbage as the count and try to allocate gigabytes.
- [`Reader::array`] checks `count * size` for overflow and bounds, then returns a
  slice of the input without copying it.
- [`Reader::within`] adds the record's name to any error raised inside it.
- [`Reader::invalid`] reports a value your format doesn't allow. Save
  [`Reader::position`] before the read so that the error points at the value.
- [`Reader::finish`] returns an error if any input is left unread.

An error often means that the parser misread an earlier field, not that the file
is damaged. Start at the field the error names and check the ones read before it.
Offsets count from the start of the slice you passed to [`Reader::new`].

# Write a model

[`Writer`] appends fields in the order you write them. This writes the model
from the example above.

```rust
use df_binio::Writer;

let vertices = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
let stride = 4;

let mut w = Writer::new("dme");
w.bytes(b"DMOD")
    .u32(3)  // version
    .u32(1); // mesh count
w.within("meshes[0]", |w| {
    w.u32(stride)
        .item_count("vertex_count", vertices.len() / stride as usize)?
        .bytes(&vertices);
    Ok(())
})?;
assert_eq!(w.as_slice().len(), 32);
# Ok::<(), df_binio::Error>(())
```

[`Writer::item_count`] returns an error if the count doesn't fit in 32 bits, where
`as u32` would silently truncate it. [`Writer::within`] names the record in that
error, as it does for [`Reader`].

# ForgeLight variable-length integers

Some ForgeLight packet fields, such as the state in a movement update, take one
to four bytes depending on their value. Use `uvar` for unsigned fields and `svar`
for signed ones.

```rust
use df_binio::{Reader, Writer};

let mut w = Writer::new("movement");
w.uvar("state", 673)?.svar("speed", -157)?;
assert_eq!(w.as_slice(), &[0x85, 0x0a, 0xeb, 0x04]);

let mut r = Reader::new("movement", w.as_slice());
assert_eq!(r.uvar("state")?, 673);
assert_eq!(r.svar("speed")?, -157);
# Ok::<(), df_binio::Error>(())
```

## How the integers are encoded

You only need this to read a packet by hand or to write your own decoder. The
lowest bits of the first byte say how many more bytes follow, from zero to three.
All the bytes together form one little-endian number, with the value in the bits
above those.

| Type | Lowest bits | Value | Limit |
| --- | --- | --- | --- |
| `uvar` | Bits 0–1: extra bytes | Shift right by 2 | 1,073,741,823 |
| `svar` | Bit 0: 1 if negative, bits 1–2: extra bytes | Shift right by 3 | ±536,870,911 |

For example, the state above is stored as `85 0a`, or `0x0a85`. Its lowest two
bits are `01`, so one more byte follows the first, and `0x0a85 >> 2` is 673.

[`Writer::uvar`] and [`Writer::svar`] use the fewest bytes that fit and return an
error for values past the limit. [`Reader::uvar`] and [`Reader::svar`] also accept
longer encodings.
