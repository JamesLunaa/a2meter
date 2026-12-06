"""Read `<capture>.markers.txt` files written by tools/marker.py."""

import bisect
from dataclasses import dataclass
from pathlib import Path

CAPTURE_SUFFIXES = (".pcapng", ".pcap")


@dataclass(frozen=True, slots=True)
class Marker:
    index: int  # 1-based, in file order
    ts: float
    label: str

    def name(self) -> str:
        return f"M{self.index}" + (f' "{self.label}"' if self.label else "")


def default_markers_path(capture: str | Path) -> Path:
    path = Path(capture)
    if path.suffix.lower() in CAPTURE_SUFFIXES:
        path = path.with_suffix("")
    return path.with_name(path.name + ".markers.txt")


def parse_markers(text: str) -> list[Marker]:
    markers = []
    for lineno, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        ts, _, label = line.partition("\t")
        try:
            markers.append(Marker(len(markers) + 1, float(ts), label.strip()))
        except ValueError:
            raise ValueError(f"markers line {lineno}: bad timestamp {ts!r}") from None
    return markers


def load_markers(path: str | Path) -> list[Marker]:
    path = Path(path)
    return parse_markers(path.read_text(encoding="utf-8")) if path.exists() else []


def marker_ref(markers: list[Marker], ts: float) -> str:
    """Describe `ts` relative to the last marker at or before it (or the first marker)."""
    if not markers:
        return ""
    i = bisect.bisect_right(markers, ts, key=lambda m: m.ts) - 1
    m = markers[max(i, 0)]
    return f"{m.name()} {ts - m.ts:+.3f}s"
