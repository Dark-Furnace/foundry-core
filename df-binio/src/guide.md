Read and write little-endian game assets and ForgeLight packets.

For a single integer, [`u32::from_le_bytes`] may be all you need. In a file
with hundreds of nested records, you also need to check each read against
the remaining input and track which record you were parsing when it failed.
[`Reader`] handles those checks and combines the names you supply into a
**field path** such as `meshes[2].vertex_count` (the third mesh's vertex count).
The **byte offset** tells you where to look in the input slice, starting at zero.

Choose the operation that matches what the format tells you about the data.

- For a fixed stride, [borrow a vertex stream](#borrow-a-vertex-stream)
  with one check for the entire block.
- For variable-size records, [check the count](#read-counted-sequences)
  before allocating, then validate each item as you read it.
- For nested records, [attach the record index](#locate-malformed-fields)
  so callers can report failures without rebuilding the field path.
- For packet fields whose width depends on their value, use
  [ForgeLight variable-length integers](#forgelight-variable-length-integers).

You specify the field order, validation rules and padding. [`Writer`]
appends the fields in the order you write them.

# Write and read a record

```rust
use df_binio::{Reader, Writer};

let mut w = Writer::with_capacity(16);
w.bytes(b"DEMO").u32(42).cstr(b"Example");
let data = w.into_inner();
let mut r = Reader::new("demo", &data);
r.magic(b"DEMO")?;
let id = r.u32("id")?;
let name = r.cstr("name")?;
r.finish()?;
assert_eq!((id, name), (42, b"Example".as_slice()));
# Ok::<(), df_binio::Error>(())
```

The name borrows its bytes from `data`, so reading it requires no allocation.
Use `name.to_vec()` if the name must outlive the input. To display it as text,
decode the bytes using the encoding specified by the format.

# Borrow a vertex stream

A model loader may need to pass a large vertex buffer to a renderer without
decoding every vertex. In this simplified mesh record, a vertex count and a
stride (bytes per vertex) precede the raw stream. A material ID follows it.

```rust
use df_binio::{Bytes, Reader, Result};

fn read_mesh(data: &[u8]) -> Result<(Bytes<'_>, u32)> {
    let mut r = Reader::new("model", data);
    let mesh = r.within("meshes[0]", |r| {
        let count = r.u32("vertex_count")?;
        let at = r.pos();
        let stride = r.u32("stride")?;
        if stride == 0 {
            return Err(r.invalid("stride", at, "expected a nonzero stride"));
        }
        let vertices = r.array("vertices", count.into(), stride.into())?;
        let material = r.u32("material_id")?;
        Ok((Bytes::Borrowed(vertices), material))
    })?;
    r.finish()?;
    Ok(mesh)
}

let data = [
    2, 0, 0, 0,  4, 0, 0, 0,  // two vertices, four bytes each
    1, 2, 3, 4,  5, 6, 7, 8,  // vertex data
    9, 0, 0, 0,               // material ID
];
let (vertices, material) = read_mesh(&data)?;
assert_eq!(vertices.as_ref(), &data[8..16]);
assert_eq!(material, 9);
assert!(matches!(read_mesh(&data[..12]),
    Err(df_binio::Error::Truncated { field, offset: 8, need: 8, left: 4, .. })
        if field == "meshes[0].vertices"));
# Ok::<(), df_binio::Error>(())
```

[`Reader::array`] checks the product of the count and stride for overflow,
then checks that the bytes fit. The slice borrows from the input, so you can
keep reading the next field while holding the slice. Use [`Bytes`] when
the same model type also needs to hold edited data. Calling `to_mut()` on
borrowed bytes copies them into an owned buffer on the first edit.

The parser must still check which strides the vertex format permits.
A wrong stride can fit in the input and shift the material ID to the wrong
offset.

# Validate field values

Suppose the format reserves ID zero. Save the cursor position before reading
the ID so that [`Reader::invalid`] points to its first byte. By the time you
check the value, the cursor already points to the name.

```rust
use df_binio::{Reader, Result};

fn read_id(r: &mut Reader<'_>) -> Result<u32> {
    let at = r.pos();
    let id = r.u32("id")?;
    if id == 0 {
        return Err(r.invalid("id", at, "zero is reserved"));
    }
    Ok(id)
}

let mut r = Reader::new("demo", b"DEMO\0\0\0\0Example\0");
r.magic(b"DEMO")?;
let err = read_id(&mut r).unwrap_err();
assert_eq!(err.to_string(), "demo: id at 0x4: zero is reserved");
assert_eq!(r.pos(), 8);
# Ok::<(), df_binio::Error>(())
```

# Read counted sequences

A short file can claim to contain millions of IDs. Before allocating space,
use [`Reader::count`] to check that the remaining bytes can hold at least
the minimum encoded size of each item. Here each ID occupies two bytes.
Even a valid file can exceed your memory budget, so this example also sets
an application limit of 4,096 IDs.

```rust
use df_binio::Reader;

let mut r = Reader::new("demo", &[2, 0, 0, 0, 42, 0, 99, 0]);
let at = r.pos();
let count = r.count("id_count", 2)?;
if count > 4096 {
    return Err(r.invalid("id_count", at, "too many IDs"));
}
let mut ids = Vec::with_capacity(count as usize);
for i in 0..count {
    ids.push(r.u16(&format!("ids[{i}]"))?);
}
r.finish()?;
assert_eq!(ids, [42, 99]);
# Ok::<(), df_binio::Error>(())
```

To write a counted sequence, use [`Writer::len_u32`]. Casting the length with
`as u32` would silently truncate a length that doesn't fit. `len_u32` returns
an error with the format and field names you pass.

```rust
use df_binio::{Reader, Writer};

let ids = [42u16, 99];
let mut w = Writer::new();
w.len_u32("demo", "id_count", ids.len())?;
for id in ids {
    w.u16(id);
}
assert_eq!(w.as_slice(), &[2, 0, 0, 0, 42, 0, 99, 0]);
assert_eq!(Reader::new("demo", w.as_slice()).count("id_count", 2)?, 2);
# Ok::<(), df_binio::Error>(())
```

# Locate malformed fields

Suppose you're parsing the third mesh in a model. Its record starts with a
four-byte version followed by a four-byte vertex count. Only five bytes remain.

```text
Offset   00 01 02 03   04
Bytes    01 00 00 00   09
         | version |   | first byte of vertex count
```

Pass the mesh index to [`Reader::within`] so that a failed read identifies
both the mesh and the field.

```rust
use df_binio::Reader;

let mut r = Reader::new("demo", &[1, 0, 0, 0, 9]);
let err = r.within("meshes[2]", |r| {
    r.u32("version")?;
    r.u32("vertex_count")
}).unwrap_err();
assert_eq!(err.to_string(),
    "demo: meshes[2].vertex_count at 0x4 needs 4 bytes, but only 1 are left");
assert_eq!(r.pos(), 4);
# Ok::<(), df_binio::Error>(())
```

To investigate `meshes[2].vertex_count`, go to offset `0x4` in the input.
If you passed a slice of a larger file, add the slice's starting offset to
find the byte in a hex editor. Here you'll see `09` with three bytes missing.
If the file looks complete, check the widths and counts of earlier fields.
A mistake there can shift the cursor long before a read fails.

## Continue after an error

A read that runs out of input leaves the cursor where it was, so you can try
a shorter read at the same position. There are three exceptions.

- [`Reader::uvar`] and [`Reader::svar`] keep the first byte if the bytes after it are missing.
- [`Reader::count`] advances past a count that it rejects as too large.
- [`Reader::magic`] advances past a signature that doesn't match.

[`Reader::within`] restores the field path after an error but not the cursor,
so reads that succeeded inside it stay consumed. If you call [`Reader::push`]
and [`Reader::pop`] yourself, an early `?` skips the `pop` and later errors
name the wrong record.

# ForgeLight variable-length integers

A movement update can mix an unsigned state with signed position components.
In this simplified payload, each field takes one to four bytes. Using a
fixed-width `u32` for the state would consume part of the position.

```rust
use df_binio::{Reader, Writer};

let mut w = Writer::new();
w.uvar("movement", "state", 4)?;
for (field, component) in [("position.x", 100), ("position.y", -157), ("position.z", 0)] {
    w.svar("movement", field, component)?;
}

let mut r = Reader::new("movement", w.as_slice());
let state = r.uvar("state")?;
let position = r.within("position", |r| {
    Ok([r.svar("x")?, r.svar("y")?, r.svar("z")?])
})?;
r.finish()?;
assert_eq!((state, position), (4, [100, -157, 0]));
# Ok::<(), df_binio::Error>(())
```

Both writer methods return a [`Result`] because the encoding holds fewer
bits than the Rust input types. The error carries the format and field names
you pass. Propagate it with `?` so the caller can discard an incomplete packet.

## Wire layout

Read the first byte to determine the total width, then interpret all bytes together
as one little-endian word. These encodings differ from LEB128.

- [`Reader::uvar`] uses bits 0–1 for the number of additional bytes.
  Shift the word right by two to obtain the value.
- [`Reader::svar`] uses bit 0 for the sign (1 means negative) and bits 1–2
  for the additional byte count. Shift right by three to obtain the magnitude.

| Bytes | Unsigned bits | Magnitude bits |
| --- | --- | --- |
| 1 | 6 | 5 |
| 2 | 14 | 13 |
| 3 | 22 | 21 |
| 4 | 30 | 29 |

Readers accept longer encodings and decode negative zero as zero.
Writers use the shortest width and reject unsigned values above 1,073,741,823
or signed magnitudes above 536,870,911 before appending any bytes.

```rust
use df_binio::Writer;

let mut w = Writer::new();
w.uvar("demo", "a", 4)?
    .uvar("demo", "b", 673)?
    .svar("demo", "c", 100)?
    .svar("demo", "d", -157)?;
assert_eq!(w.as_slice(), &[
    0x10,       // unsigned 4
    0x85, 0x0a, // unsigned 673
    0x22, 0x03, // signed 100
    0xeb, 0x04, // signed -157
]);
# Ok::<(), df_binio::Error>(())
```

For example, 673 needs more than six bits, so the writer uses two bytes.
Shift 673 left by two bits and set the low bits to `01` for one additional
byte. The result is `0x0a85`, stored in little-endian order as `85 0a`.
