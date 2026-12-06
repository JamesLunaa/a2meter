"""Shared text formatting."""

ARROW = {"c2s": "C→S", "s2c": "S→C"}


def ascii_char(b: int) -> str:
    return chr(b) if 0x20 <= b < 0x7F else "."


def hexdump(data: bytes, offset: int = 0, width: int = 16) -> list[str]:
    """Lines like `000001a0  00 11 22 ...  |..."|`, offsets starting at `offset`."""
    lines = []
    for i in range(0, len(data), width):
        row = data[i : i + width]
        hexpart = " ".join(f"{b:02x}" for b in row).ljust(width * 3 - 1)
        lines.append(f"{offset + i:08x}  {hexpart}  |{''.join(map(ascii_char, row))}|")
    return lines


def context(data: bytes, pos: int, length: int, around: int = 16) -> str:
    """Hex of `data[pos:pos+length]` in brackets, with `around` bytes either side."""
    before = data[max(0, pos - around) : pos]
    match = data[pos : pos + length]
    after = data[pos + length : pos + length + around]
    parts = [before.hex(" "), f"[{match.hex(' ')}]", after.hex(" ")]
    return " ".join(p for p in parts if p)


def human_bytes(n: int) -> str:
    for unit in ("B", "KB", "MB"):
        if n < 1024:
            return f"{n}{unit}" if unit == "B" else f"{n:.1f}{unit}"
        n /= 1024
    return f"{n:.1f}GB"
