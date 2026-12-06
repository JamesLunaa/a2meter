"""`a2 entropy`: is a flow plain, compressed or encrypted?"""

import math
import random
import statistics
from collections import Counter
from dataclasses import dataclass
from functools import cache

from a2tools import decompress
from a2tools.capture import load
from a2tools.fmt import ARROW
from a2tools.reassembly import DirStream

HEADER_POSITIONS = 16
SAMPLE_CHUNKS = 5000
RATIO_BUCKETS = (0.5, 0.75, 0.9, 0.95, 0.98)


def shannon(data: bytes) -> float:
    """Bits per byte, 0..8."""
    n = len(data)
    if not n:
        return 0.0
    return max(0.0, -sum(c / n * math.log2(c / n) for c in Counter(data).values()))


@cache
def random_entropy(n: int) -> float:
    """Expected Shannon entropy of n random bytes (below 8 for small n)."""
    if n >= 4096:
        return 8 - 255 / (2 * n * math.log(2))  # Miller-Madow bias
    rng = random.Random(n)
    return statistics.fmean(shannon(rng.randbytes(n)) for _ in range(32))


def chi_square_z(data: bytes) -> float:
    """How far the byte histogram is from uniform, in standard deviations (random ≈ 0..3)."""
    expected = len(data) / 256
    counts = Counter(data)
    chi2 = sum((counts.get(b, 0) - expected) ** 2 / expected for b in range(256))
    return (chi2 - 255) / math.sqrt(2 * 255)


@dataclass
class Report:
    windows: list[tuple[int, float]]  # (offset, entropy)
    window_size: int
    ratio: float  # median window entropy / random entropy
    chunk_ratio: float | None  # median per-packet ratio
    positions: list[tuple[float, float]]  # per header position: (entropy, random entropy)
    chi_z: float | None
    probe: decompress.Probe

    @property
    def level(self) -> str:
        if self.ratio < 0.75:
            return "PLAIN"
        return "MIXED" if self.ratio < 0.97 else "RANDOM"

    @property
    def header_positions(self) -> int:
        """Leading packet positions that are clearly structured (lengths, opcodes...)."""
        return sum(h / rh < 0.5 for h, rh in self.positions)

    @property
    def encrypted(self) -> bool:
        return self.verdict().startswith("LIKELY ENCRYPTED")

    def verdict(self) -> str:
        compressed = self.probe.verdict()
        if compressed:
            return f"COMPRESSED: {compressed}"
        if self.level == "RANDOM":
            if self.header_positions >= 2:
                return (f"RANDOM-LOOKING BODIES with a readable header ({self.header_positions} structured "
                        "bytes at packet start): bodies likely encrypted. Check with `find` first")
            if self.chi_z is not None and self.chi_z > 4:
                return "LIKELY ENCRYPTED (random-looking, but bytes not uniform: could be compression we don't recognize)"
            return "LIKELY ENCRYPTED (random-looking, uniform bytes, nothing decompresses)"
        if self.level == "MIXED":
            return "MIXED: plain structure with random-looking parts (encrypted/compressed fields, or dense binary)"
        return "PLAIN (structured). If `find` never matches known values, suspect XOR-style obfuscation"


def analyze(stream: DirStream, window: int = 1024, max_chunks: int = 500) -> Report:
    data = stream.data
    size = min(window, len(data)) or 1
    windows = [(i, shannon(data[i : i + size])) for i in range(0, len(data) - size + 1, size)]
    ratio = statistics.median(h for _, h in windows) / random_entropy(size) if windows else 0.0

    chunks = [data[c.offset : c.offset + c.length] for c in stream.chunks[:SAMPLE_CHUNKS]]
    long_chunks = [c for c in chunks if len(c) >= 32]
    chunk_ratio = (
        statistics.median(shannon(c) / random_entropy(len(c)) for c in long_chunks) if long_chunks else None
    )

    positions = []
    for pos in range(HEADER_POSITIONS):
        column = bytes(c[pos] for c in chunks if len(c) > pos)
        if len(column) < 8:
            break
        positions.append((shannon(column), random_entropy(len(column))))

    chi_z = chi_square_z(data) if len(data) >= 2048 else None
    return Report(windows, size, ratio, chunk_ratio, positions, chi_z, decompress.probe(stream, max_chunks))


def add_parser(sub) -> None:
    p = sub.add_parser("entropy", help="entropy per chunk: plain, compressed or encrypted?")
    p.add_argument("pcap")
    p.add_argument("--flow", type=int, required=True, help="flow number from `a2 streams`")
    p.add_argument("--dir", choices=("c2s", "s2c", "both"), default="both")
    p.add_argument("--window", type=int, default=1024, help="window size in bytes")
    p.add_argument("--windows", action="store_true", help="list every window")
    p.set_defaults(func=run)


def bar(ratio: float, width: int = 30) -> str:
    return "█" * round(min(ratio, 1) * width)


def run(args) -> int:
    cap = load(args.pcap, keep={args.flow})
    flow = cap.flow(args.flow)
    print(flow.label())
    encrypted = False
    for stream in flow.streams():
        if args.dir not in ("both", stream.direction):
            continue
        print(f"\n{ARROW[stream.direction]}: {len(stream.data)} bytes, {len(stream.chunks)} chunks")
        if not stream.data:
            continue
        r = analyze(stream, args.window)
        rnd = random_entropy(r.window_size)
        hs = [h for _, h in r.windows]
        print(f"  windows of {r.window_size}B: median {statistics.median(hs):.2f} bits/byte "
              f"(min {min(hs):.2f}, max {max(hs):.2f}; random data ≈ {rnd:.2f}) → {r.ratio:.0%} of random")  # fmt: skip
        if r.chunk_ratio is not None:
            print(f"  per packet (≥32B): median {r.chunk_ratio:.0%} of random")
        if r.chi_z is not None:
            print(f"  byte histogram vs uniform: z = {r.chi_z:.1f} (random data ≈ 0..3)")

        counts = Counter(sum(h / rnd >= b for b in RATIO_BUCKETS) for h in hs)
        labels = ["<50%", "50-75%", "75-90%", "90-95%", "95-98%", "≥98%"]
        print("  window histogram (% of random):")
        for i, label in enumerate(labels):
            n = counts.get(i, 0)
            print(f"    {label:>7} {n:6}  {bar(n / len(hs))}")

        if r.positions:
            print("  entropy by position from packet start (low = header/structure):")
            print("    " + " ".join(f"+{i:<4}" for i in range(len(r.positions))))
            print("    " + " ".join(f"{h / rh:<5.0%}" for h, rh in r.positions))

        if args.windows:
            print("  windows:")
            for off, h in r.windows:
                t = cap.rel(stream.chunk_at(off).ts)
                print(f"    @{off:#010x} {t:+10.3f}s {h:5.2f} {bar(h / rnd)}")

        encrypted |= r.encrypted
        print(f"  verdict: {r.verdict()}")

    if encrypted:
        print("\n⚠ Looks encrypted. Project rule: stop and report before trying anything else.")
    return 0
