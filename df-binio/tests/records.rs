//! Binary record round trips and malformed input diagnostics.

use df_binio::{Error, Reader, Writer};

#[test]
fn checked_strings_round_trip() {
    let mut w = Writer::new("t");
    w.try_cstr("empty", b"").unwrap();
    w.try_cstr("name", b"\xffa").unwrap().u8(42);
    let mut r = Reader::new("t", w.as_slice());
    assert_eq!(r.cstr("empty").unwrap(), b"");
    assert_eq!(r.cstr("name").unwrap(), b"\xffa");
    assert_eq!(r.u8("flags"), Ok(42));
    r.finish().unwrap();
}

#[test]
fn checked_strings_reject_nuls_without_writing() {
    let mut w = Writer::new("t");
    w.u8(7);
    for value in [b"\0ab", b"a\0b", b"ab\0"] {
        let err = w.within("mesh", |w| w.try_cstr("name", value).map(|_| ()));
        assert!(matches!(err, Err(Error::Invalid { field, offset: 1, .. })
            if field == "mesh.name"));
        assert_eq!(w.as_slice(), &[7]);
    }
    w.cstr(b"a\0b");
    assert_eq!(w.as_slice(), b"\x07a\0b\0");
}

#[test]
fn shortest_integer_encodings() {
    for width in 1..=4 {
        let max = (1u32 << (8 * width - 2)) - 1;
        let min = if width == 1 { 0 } else { (max + 1) >> 8 };
        for value in [min, max] {
            let mut w = Writer::new("t");
            w.uvar("n", value).unwrap();
            assert_eq!(w.as_slice().len(), width);
            assert_eq!(Reader::new("t", w.as_slice()).uvar("n"), Ok(value));
            for signed in [(value >> 1) as i32, -((value >> 1) as i32)] {
                let mut w = Writer::new("t");
                w.svar("n", signed).unwrap();
                assert_eq!(w.as_slice().len(), width);
                assert_eq!(Reader::new("t", w.as_slice()).svar("n"), Ok(signed));
            }
        }
    }
}

#[test]
fn out_of_range_writes_are_atomic() {
    let mut w = Writer::new("t");
    w.u8(7);
    for value in [1 << 30, u32::MAX] {
        assert!(matches!(
            w.uvar("n", value),
            Err(Error::Invalid { offset: 1, .. })
        ));
    }
    for value in [1 << 29, -(1 << 29), i32::MIN, i32::MAX] {
        assert!(matches!(
            w.svar("n", value),
            Err(Error::Invalid { offset: 1, .. })
        ));
    }
    assert_eq!(w.as_slice(), &[7]);
}

#[test]
fn headers_and_short_reads() {
    for first in 0..=255u8 {
        let data = [first, 0, 0, 0];
        for len in 1..=4 {
            let mut r = Reader::new("t", &data[..len]);
            assert_eq!(r.uvar("n").is_ok(), len > usize::from(first & 3));
            let mut r = Reader::new("t", &data[..len]);
            assert_eq!(r.svar("n").is_ok(), len > usize::from(first >> 1 & 3));
        }
    }
    assert_eq!(Reader::new("t", &[1]).svar("n"), Ok(0));
    assert_eq!(Reader::new("t", &[1, 0]).uvar("n"), Ok(0));
}

#[test]
fn records_preserve_bits() -> df_binio::Result<()> {
    let mut w = Writer::new("t");
    let nan = 0x7fc0_1234;
    w.u8(9)
        .u16(0xabcd)
        .u32(42)
        .u64(u64::MAX)
        .f32(f32::from_bits(nan))
        .f32s(&[1., -2.])
        .cstr(b"a\0b");
    assert_eq!(&w.as_slice()[..3], &[9, 0xcd, 0xab]);
    let mut r = Reader::new("t", w.as_slice());
    assert_eq!(r.u8("a")?, 9);
    assert_eq!(r.u16("b")?, 0xabcd);
    assert_eq!(r.u32("c")?, 42);
    assert_eq!(r.u64("d")?, u64::MAX);
    assert_eq!(r.f32("e")?.to_bits(), nan);
    assert_eq!(r.f32s::<2>("f")?, [1., -2.]);
    assert_eq!(r.cstr("g")?, b"a");
    assert!(r.finish().is_err());
    assert_eq!(r.cstr("h")?, b"b");
    r.finish()
}

#[test]
fn malformed_records_preserve_diagnostics() {
    let mut r = Reader::new("t", &[3, 0, 0, 0, 7]);
    assert_eq!(r.array("empty", 0, u64::MAX).unwrap(), b"");
    assert!(matches!(
        r.array("large", u64::MAX, 2),
        Err(Error::Invalid { offset: 0, .. })
    ));
    assert!(matches!(
        r.item_count("n", 0),
        Err(Error::Invalid { offset: 0, .. })
    ));
    let err = r.within("items[0]", |r| r.within("header", |r| r.uvar("id")));
    assert!(
        matches!(err, Err(Error::Truncated{offset:5, field,..}) if field=="items[0].header.id")
    );
    assert!(matches!(r.u8("end"), Err(Error::Truncated{field,..}) if field=="end"));
    let mut r = Reader::new("t", b"ab");
    assert!(r.cstr("text").is_err());
    assert_eq!(r.position(), 0);
    assert!(r.magic(b"cd").is_err());
    assert_eq!(r.position(), 2);
}

#[test]
fn error_messages_name_the_field() {
    let mut r = Reader::new("t", &[1, 0, 0, 0, 9, 9]);
    r.u32("a").unwrap();
    assert_eq!(
        r.finish().unwrap_err().to_string(),
        "t: trailing data at 0x4: 2 bytes left over at the end"
    );
    assert_eq!(
        Reader::new("t", b"PACK")
            .magic(&[0xff, b'P', 1, 2])
            .unwrap_err()
            .to_string(),
        r#"t: magic at 0x0: found "PACK", expected "\xffP\x01\x02""#
    );
    let mut w = Writer::new("t");
    assert_eq!(
        w.uvar("state", 1 << 30).unwrap_err().to_string(),
        "t: state at 0x0: 1073741824 exceeds the uvar maximum of 1073741823"
    );
    assert_eq!(
        w.svar("position.y", -(1 << 29)).unwrap_err().to_string(),
        "t: position.y at 0x0: -536870912 is outside the svar range of -536870911 to 536870911"
    );
}

#[test]
fn lengths_round_trip() {
    let mut w = Writer::new("t");
    w.item_count("n", 2).unwrap().bytes(&[7, 8]);
    assert_eq!(w.as_slice(), &[2, 0, 0, 0, 7, 8]);
    assert_eq!(Reader::new("t", w.as_slice()).item_count("n", 1), Ok(2));
}

#[test]
#[cfg(target_pointer_width = "64")]
fn oversized_lengths_are_atomic() {
    let mut w = Writer::new("t");
    w.u8(7);
    assert!(matches!(
        w.item_count("n", u32::MAX as usize + 1),
        Err(Error::Invalid { format: "t", field, offset: 1, .. }) if field == "n"
    ));
    assert_eq!(w.as_slice(), &[7]);
}

#[test]
fn failed_reads_leave_documented_positions() {
    let mut r = Reader::new("t", &[3]);
    assert!(r.u16("n").is_err());
    assert!(r.f32s::<2>("n").is_err());
    assert!(r.array("n", 2, 2).is_err());
    assert!(r.item_count("n", 1).is_err());
    assert!(r.magic(b"ab").is_err());
    assert_eq!(r.position(), 0);
    assert!(r.uvar("n").is_err());
    assert_eq!(r.position(), 1);
}

#[test]
fn signed_and_wide_numbers_round_trip() -> df_binio::Result<()> {
    let mut w = Writer::new("t");
    w.i8(-2)
        .i16(-2)
        .i32(i32::MIN)
        .i64(i64::MIN)
        .f64(-0.5)
        .bytes(&[1, 2, 3]);
    assert_eq!(&w.as_slice()[..3], &[0xfe, 0xfe, 0xff]);
    let mut r = Reader::new("t", w.as_slice());
    assert_eq!(r.i8("a")?, -2);
    assert_eq!(r.i16("b")?, -2);
    assert_eq!(r.i32("c")?, i32::MIN);
    assert_eq!(r.i64("d")?, i64::MIN);
    assert_eq!(r.f64("e")?, -0.5);
    assert_eq!(r.byte_array("f")?, [1, 2, 3]);
    r.finish()
}

#[test]
fn writer_errors_name_the_enclosing_records() {
    let mut w = Writer::new("t");
    let err = w
        .within("items[1]", |w| {
            w.u8(1);
            w.within("header", |w| w.uvar("id", u32::MAX).map(|_| ()))
        })
        .unwrap_err();
    assert!(
        matches!(err, Error::Invalid { format: "t", field, offset: 1, .. } if field == "items[1].header.id")
    );
    assert_eq!(w.as_slice(), &[1]);
    let err = w.svar("speed", i32::MAX).unwrap_err();
    assert!(matches!(err, Error::Invalid { field, .. } if field == "speed"));
}
