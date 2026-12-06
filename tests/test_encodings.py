import struct

from a2tools.encodings import encodings_for, parse_value, varint, zigzag


def test_varint_and_zigzag():
    assert varint(0) == b"\x00"
    assert varint(300) == b"\xac\x02"
    assert zigzag(-1) == b"\x01"
    assert zigzag(1) == b"\x02"
    assert zigzag(-300) == varint(599)


def test_encodings_for_int():
    enc = dict(encodings_for(12345))
    assert enc["u16le"] == b"\x39\x30"
    assert enc["u16be"] == b"\x30\x39"
    assert enc["u32le"] == b"\x39\x30\x00\x00"
    assert enc["u64be"] == b"\x00" * 6 + b"\x30\x39"
    assert enc["varint"] == varint(12345)
    assert enc["f32le"] == struct.pack("<f", 12345)
    assert enc["f64be"] == struct.pack(">d", 12345)


def test_large_value_skips_small_widths():
    names = {n for n, _ in encodings_for(70000)}
    assert "u16le" not in names and "u32le" in names


def test_identical_patterns_merge_and_min_len():
    assert "u16le/u16be" in dict(encodings_for(0))
    assert all(len(p) >= 2 for _, p in encodings_for(5))
    assert dict(encodings_for(5, min_len=1))["varint"] == b"\x05"


def test_parse_value():
    assert parse_value("12345") == 12345
    assert parse_value("0x10") == 16
    assert parse_value("1.5") == 1.5


def test_float_only_value():
    names = {n for n, _ in encodings_for(1.5)}
    assert names == {"f32le", "f32be", "f64le", "f64be"}
