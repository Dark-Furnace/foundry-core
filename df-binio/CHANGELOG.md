# Changelog

This project follows [Semantic Versioning](https://semver.org/).

## 0.1.0 (unreleased)

First release.

- `Reader` reads little-endian numbers, byte slices, NUL-terminated strings and
  counted items from a byte slice, with bounds checks.
- `Writer` appends the same fields to a buffer.
- `Writer::try_cstr` checks for embedded NULs before writing a string.
- `Error` reports the format, field path and byte offset of a failure. `within`
  adds enclosing records to the path.
- `uvar` and `svar` read and write ForgeLight's variable-length integers.
