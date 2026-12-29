//! ForgeLight compatibility and incremental checksum tests.

use df_hashes::*;

#[test]
fn pack2_stored_bytes() {
    // Bitwise CRC-32C over 54 6d 4e 38 57 40 c4 d0 followed by ASCII "example".
    assert_eq!(
        pack2_data_hash(0xd0c4_4057_384e_6d54, b"example"),
        0xc23e_905c
    );
}

#[test]
fn only_ascii_letters_change() {
    let name = " é/a\\b.dds ";
    let expected = " é/A\\B.DDS ".as_bytes();
    // CRC-64 of `expected`, from a separate Python implementation.
    assert_eq!(pack2_name_hash(name), 0x5cd5_fefe_905a_fcda);
    assert_eq!(jenkins_oaat_upper(name), jenkins_oaat(expected));
}

#[test]
fn every_crc_split() {
    let input = b"123456789";
    for split in 0..=input.len() {
        let (a, b) = input.split_at(split);
        assert_eq!(crc32_update(crc32(a), b), 0xcbf4_3926);
        assert_eq!(crc32c_update(crc32c(a), b), 0xe306_9283);
    }
    assert_eq!((crc32(b""), crc32c(b""), pack2_name_hash("")), (0, 0, 0));
}

#[test]
fn decimal_locale_keys() {
    // Computed with a separate Python implementation of lookup2. The keys are
    // 13 to 22 bytes long, so they cover each part of the final partial block.
    for (id, expected) in [
        (0, 0x9a332dba),
        (42, 0x23240864),
        (1234, 0x99455895),
        (12345, 0x4d105299),
        (123456, 0xe2426068),
        (1234567, 0xee0ac466),
        (12345678, 0xada2e04e),
        (123456789, 0x5c853ebe),
        (4294967295, 0x9be3fe0b),
    ] {
        assert_eq!(locale_hash(id), expected, "ID {id}");
    }
}

#[test]
fn lookup2_block_boundaries() {
    // From the same Python implementation: no input, and one full 12-byte block.
    assert_eq!(jenkins_lookup2(b""), 0xbd49d10d);
    assert_eq!(jenkins_lookup2(b"Global.Text."), 0xe48c9f5a);
}

#[test]
fn lookup2_binary_prefixes() {
    // Independent JavaScript reference using zero-padded little-endian words.
    // Lengths 12..=25 cover every tail size and the second block boundary.
    let key: Vec<_> = (0..25u8).map(|i| i.wrapping_mul(37)).collect();
    let expected = [
        0x002eb6e5, 0x8125729e, 0xb5a1ee7e, 0xefe34f11, 0xeec2f7ef, 0xfce4490b, 0x5ca48d3d,
        0xd6e87668, 0xd1435710, 0x2997d705, 0xa4f2ce18, 0xbda0473d, 0x9c60b7fb, 0x87c6d921,
    ];
    for (len, hash) in (12..).zip(expected) {
        assert_eq!(jenkins_lookup2(&key[..len]), hash, "length {len}");
    }
}

#[test]
fn names_can_be_raw_bytes() {
    let name = b"caf\xe9.dds";
    // CRC-64 of `CAF\xe9.DDS`, from a separate Python implementation.
    assert_eq!(pack2_name_hash(name), 0x0f9e_56dd_9562_f37d);
    assert_eq!(jenkins_oaat_upper(name), jenkins_oaat(b"CAF\xe9.DDS"));
    assert_eq!(pack2_name_hash("a.dds"), pack2_name_hash(b"a.dds"));
    assert_eq!(jenkins_oaat("a.dds"), jenkins_oaat(b"a.dds"));
    assert_eq!(jenkins_lookup2("a.dds"), jenkins_lookup2(b"a.dds"));
}
