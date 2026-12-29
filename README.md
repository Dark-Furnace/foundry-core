# Foundry Core

Foundry Core is a collection of Rust libraries for Dark Furnace projects and
other tools that read and write ForgeLight game assets. The crates handle
binary layouts, archive checksums and the hashing conventions used to
reference assets across files.

## Libraries

Browse the [workspace documentation](https://dark-furnace.github.io/foundry-core/)
for the latest code on `main`. The links below point to published releases.

| Crate | Use it to | Documentation |
| --- | --- | --- |
| [`df-binio`](df-binio) | Read and write binary records, decode ForgeLight variable-length integers and locate malformed fields. | [Binary I/O guide](https://docs.rs/df-binio/) |
| [`df-hashes`](df-hashes) | Find assets by name, verify archive contents and reproduce material, texture and localization identifiers. | [Hashing guide](https://docs.rs/df-hashes/) |

For example, a Pack2 archive reader can use `df-binio` to parse index entries
and `df-hashes` to find an asset by name and verify its stored contents.

## Getting started

Both crates require Rust 1.85 or newer. Each has its own release cycle and
can be used independently. Add the crates you need to your project's `Cargo.toml`.

```toml
[dependencies]
df-binio = "0.1"
df-hashes = "0.1"
```

## Development

### Documentation

Edit the [overview](docs/src/overview.md) to change the landing page and
its API links. Add file format guides under `docs/src/formats/` and list
each chapter in [SUMMARY.md](docs/src/SUMMARY.md).

Install mdBook once with `cargo +stable install mdbook --version 0.5.4 --locked`.
To preview the whole site, run these commands in Bash (Git Bash on Windows)
and open `target/site/index.html`. Copy the API docs after each book build
because mdBook clears its output directory.

```sh
cargo +stable doc --workspace --no-deps --locked
mdbook build docs
cp -Rn target/doc/. target/site/
bash docs/check-links.sh
```

### Tests and checks

Run the workspace tests, including the examples in the crate guides and
crate READMEs.

```sh
cargo test --workspace --locked
```

Build and browse the guides and API documentation locally.

```sh
cargo doc --workspace --no-deps --open
```

Before submitting changes, run the other checks that CI runs. `cargo package`
needs a clean checkout, so commit first or add `--allow-dirty`.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
RUSTDOCFLAGS=-Dwarnings cargo doc --workspace --no-deps --locked
cargo package --workspace --locked
```

In PowerShell, run `$env:RUSTDOCFLAGS = "-Dwarnings"` first, then the
`cargo doc` command without the prefix.

## Releasing a crate

From a clean checkout, inspect the files Cargo will package, then run the
publication checks without uploading the crate. Replace `df-binio` with
`df-hashes` to check the hashing crate.

```sh
cargo package --list -p df-binio
cargo publish --dry-run -p df-binio
```

## License

Foundry Core is licensed under the [GNU Affero General Public License](LICENSE),
version 3 or later (`AGPL-3.0-or-later`).
