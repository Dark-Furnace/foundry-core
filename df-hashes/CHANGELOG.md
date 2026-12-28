# Changelog

This project follows [Semantic Versioning](https://semver.org/).

## 0.1.0 (unreleased)

First release.

- `pack2_name_hash` finds assets in a Pack2 index.
- `crc32`, `crc32c` and `pack2_data_hash` verify archive contents. `crc32_update`
  and `crc32c_update` do it in chunks.
- `jenkins_oaat` and `jenkins_oaat_upper` identify material definitions, shader
  parameters and textures.
- `locale_hash` and `jenkins_lookup2` compute localization keys.
