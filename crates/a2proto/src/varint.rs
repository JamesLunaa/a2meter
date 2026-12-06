//! Unsigned LEB128: 7 bits per byte, low bits first, high bit = more bytes follow.

/// Reads a varint of at most `bits` significant bits from the start of `bytes`.
/// Returns `(value, bytes used)`, or `None` if it is truncated or overflows.
pub fn read(bytes: &[u8], bits: u32) -> Option<(u64, usize)> {
    let mut value = 0u64;
    let mut shift = 0u32;
    for (i, &b) in bytes.iter().enumerate() {
        let part = u64::from(b & 0x7F);
        if shift + 7 > bits && part >> (bits - shift) != 0 {
            return None; // more significant bits than allowed
        }
        value |= part << shift;
        if b & 0x80 == 0 {
            return Some((value, i + 1));
        }
        shift += 7;
        if shift >= bits {
            return None; // continuation bit set past the last allowed byte
        }
    }
    None
}

/// Reads a 32-bit varint.
pub fn read_u32(bytes: &[u8]) -> Option<(u32, usize)> {
    read(bytes, 32).map(|(v, n)| (v as u32, n))
}

/// Appends `value` as a varint.
pub fn write(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let b = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// Number of bytes `value` takes as a varint.
pub fn len(value: u64) -> usize {
    (64 - value.max(1).leading_zeros() as usize).div_ceil(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for v in [
            0,
            1,
            127,
            128,
            300,
            16_383,
            16_384,
            u32::MAX as u64,
            u64::MAX >> 1,
        ] {
            let mut buf = Vec::new();
            write(&mut buf, v);
            assert_eq!(buf.len(), len(v), "len of {v}");
            assert_eq!(read(&buf, 64), Some((v, buf.len())));
        }
    }

    #[test]
    fn known_bytes() {
        assert_eq!(read_u32(&[0xAC, 0x02]), Some((300, 2)));
        assert_eq!(read_u32(&[0x05, 0xFF]), Some((5, 1)));
    }

    #[test]
    fn rejects_truncated_and_overflow() {
        assert_eq!(read_u32(&[0x80]), None);
        assert_eq!(read_u32(&[]), None);
        // 2^32 does not fit in 32 bits
        assert_eq!(read_u32(&[0x80, 0x80, 0x80, 0x80, 0x10]), None);
        assert_eq!(
            read_u32(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
            Some((u32::MAX, 5))
        );
        // a sixth byte is never allowed for 32 bits
        assert_eq!(read_u32(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00]), None);
    }
}
