"""Byte encodings of a known number, for `a2 find`."""

import struct

ENCODING_NAMES = (
    "u16le", "u16be", "u32le", "u32be", "u64le", "u64be",
    "varint", "zigzag", "f32le", "f32be", "f64le", "f64be",
)  # fmt: skip


def parse_value(text: str) -> int | float:
    try:
        return int(text, 0)
    except ValueError:
        return float(text)


def varint(n: int) -> bytes:
    """Unsigned LEB128 (protobuf varint)."""
    if n < 0:
        raise ValueError("varint needs a non-negative value")
    out = bytearray()
    while True:
        byte = n & 0x7F
        n >>= 7
        if n:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def zigzag(n: int) -> bytes:
    """Protobuf sint: zigzag-mapped, then varint."""
    return varint((n << 1) ^ (n >> 63) if n < 0 else n << 1)


def _int_encodings(v: int) -> list[tuple[str, bytes]]:
    out = []
    for bits in (16, 32, 64):
        if -(1 << (bits - 1)) <= v < (1 << bits):
            fmt = {16: "h", 32: "i", 64: "q"}[bits]
            fmt = fmt if v < 0 else fmt.upper()
            out += [(f"u{bits}le", struct.pack("<" + fmt, v)), (f"u{bits}be", struct.pack(">" + fmt, v))]
    if v >= 0:
        out.append(("varint", varint(v)))
    if -(1 << 63) <= v < (1 << 63):
        out.append(("zigzag", zigzag(v)))
    return out


def _float_encodings(v: float) -> list[tuple[str, bytes]]:
    out = []
    try:
        if struct.unpack("<f", struct.pack("<f", v))[0] == v:
            out += [("f32le", struct.pack("<f", v)), ("f32be", struct.pack(">f", v))]
    except OverflowError:
        pass
    out += [("f64le", struct.pack("<d", v)), ("f64be", struct.pack(">d", v))]
    return out


def encodings_for(value: int | float, min_len: int = 2) -> list[tuple[str, bytes]]:
    """All encodings of `value` as (names, pattern). Encodings that give the same
    bytes are merged into one entry named e.g. "u16le/varint"."""
    pairs = []
    if isinstance(value, int) or value.is_integer():
        pairs += _int_encodings(int(value))
    pairs += _float_encodings(float(value))

    merged: dict[bytes, list[str]] = {}
    for name, pattern in pairs:
        if len(pattern) >= min_len:
            merged.setdefault(pattern, []).append(name)
    return [("/".join(names), pattern) for pattern, names in merged.items()]
