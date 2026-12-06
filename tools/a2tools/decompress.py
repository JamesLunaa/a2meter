"""`a2 decompress`: find zlib / gzip / raw deflate / zstd / lz4 data in a flow."""

import zlib
from collections import defaultdict
from dataclasses import dataclass, field

import lz4.block
import lz4.frame
from compression import zstd

from a2tools.capture import load
from a2tools.fmt import ARROW, hexdump
from a2tools.reassembly import DirStream

MAX_IN = 1 << 16  # bytes fed to prefix codecs per attempt
MAX_OUT = 1 << 20
RAW_LZ4_OUT = 1 << 16
WHOLE_STREAM_IN = 1 << 20

ZLIB_MAGICS = (b"\x78\x01", b"\x78\x5e", b"\x78\x9c", b"\x78\xda")
GZIP_MAGIC = b"\x1f\x8b\x08"
ZSTD_MAGIC = b"\x28\xb5\x2f\xfd"
LZ4_FRAME_MAGIC = b"\x04\x22\x4d\x18"


@dataclass
class Result:
    codec: str
    offset: int  # stream offset where compressed data starts
    consumed: int
    output: bytes
    complete: bool  # codec saw the end of its stream/frame


def _finish(d, buf, out: bytes, min_out: int, need_eof: bool):
    if len(out) < min_out or (need_eof and not d.eof):
        return None
    unused = len(d.unused_data or b"") + len(getattr(d, "unconsumed_tail", b""))
    return len(buf) - unused, out, d.eof


def _inflate(buf, wbits: int, min_out: int, need_eof: bool):
    d = zlib.decompressobj(wbits)
    try:
        out = d.decompress(buf, MAX_OUT)
    except zlib.error:
        return None
    return _finish(d, buf, out, min_out, need_eof)


def try_zlib(buf, min_out):
    if len(buf) < 2 or buf[0] & 0x0F != 8 or buf[0] >> 4 > 7 or ((buf[0] << 8) | buf[1]) % 31:
        return None
    return _inflate(buf, 15, min_out, need_eof=False)  # no eof: may be sync-flushed


def try_gzip(buf, min_out):
    return _inflate(buf, 31, min_out, need_eof=False) if bytes(buf[:3]) == GZIP_MAGIC else None


def plausible(r):
    """Extra filter for codecs without a magic number: random bytes sometimes decode
    to a short run of one repeated byte."""
    return r if r and r[0] >= 12 and len(set(r[1])) > 2 else None


def try_deflate(buf, min_out):
    # No header to check, so demand a complete stream to keep random matches rare.
    return plausible(_inflate(buf, -15, min_out, need_eof=True))


def try_zstd(buf, min_out):
    if bytes(buf[:4]) != ZSTD_MAGIC:
        return None
    d = zstd.ZstdDecompressor()
    try:
        out = d.decompress(buf, MAX_OUT)
    except zstd.ZstdError:
        return None
    return _finish(d, buf, out, min_out, need_eof=False)


def try_lz4_frame(buf, min_out):
    if bytes(buf[:4]) != LZ4_FRAME_MAGIC:
        return None
    d = lz4.frame.LZ4FrameDecompressor()
    try:
        out = d.decompress(bytes(buf), MAX_OUT)
    except RuntimeError:
        return None
    return _finish(d, buf, out, min_out, need_eof=False)


def try_lz4_block(buf, min_out):
    """LZ4 block with a u32 LE uncompressed-size prefix. `buf` must be exactly the block."""
    if len(buf) < 5 or not min_out <= int.from_bytes(buf[:4], "little") <= MAX_OUT:
        return None
    try:
        out = lz4.block.decompress(bytes(buf))
    except lz4.block.LZ4BlockError:
        return None
    return len(buf), out, True


def try_lz4_raw(buf, min_out):
    """LZ4 block without size prefix. `buf` must be exactly the block."""
    try:
        out = lz4.block.decompress(bytes(buf), uncompressed_size=RAW_LZ4_OUT)
    except lz4.block.LZ4BlockError:
        return None
    return plausible((len(buf), out, True)) if len(out) >= min_out else None


# name -> (function, input kind, strong). "prefix" codecs find their own end;
# "exact" codecs need the input to end where the block ends (we use the packet end).
# Strong codecs check a magic number or size field, so a single hit is meaningful.
CODECS = {
    "zlib": (try_zlib, "prefix", True),
    "gzip": (try_gzip, "prefix", True),
    "zstd": (try_zstd, "prefix", True),
    "lz4frame": (try_lz4_frame, "prefix", True),
    "lz4block": (try_lz4_block, "exact", True),
    "deflate": (try_deflate, "prefix", False),
    "lz4raw": (try_lz4_raw, "exact", False),
}
MAGICS = {"zlib": ZLIB_MAGICS, "gzip": (GZIP_MAGIC,), "zstd": (ZSTD_MAGIC,), "lz4frame": (LZ4_FRAME_MAGIC,)}


def try_all(buf: bytes, skip: int = 8, min_out: int = 16) -> list[Result]:
    """Every codec at offsets 0..skip of a standalone buffer."""
    results = []
    view = memoryview(buf)
    for k in range(min(skip, max(len(buf) - 1, 0)) + 1):
        for name, (fn, _, _) in CODECS.items():
            if r := fn(view[k:], min_out):
                results.append(Result(name, k, *r))
    return results


@dataclass
class Probe:
    tested: int = 0
    total: int = 0
    hits: dict[tuple[str, int], list[Result]] = field(default_factory=lambda: defaultdict(list))
    whole: list[Result] = field(default_factory=list)
    magic: dict[str, list[Result]] = field(default_factory=lambda: defaultdict(list))

    def ranked(self) -> list[tuple[str, int, list[Result]]]:
        return sorted(((c, k, rs) for (c, k), rs in self.hits.items()), key=lambda x: -len(x[2]))

    def verdict(self) -> str | None:
        """Short description of the compression found, or None."""
        if self.whole:
            r = self.whole[0]
            return f"whole stream is {r.codec} from @{r.offset:#x}"
        for codec, k, rs in self.ranked():
            share = len(rs) / max(self.tested, 1)
            if share >= 0.3 or (CODECS[codec][2] and len(rs) >= 3):
                return f"{codec} at pkt+{k} in {len(rs)}/{self.tested} packets"
        return None


def probe(stream: DirStream, max_chunks: int = 500, skip: int = 8, min_out: int = 16) -> Probe:
    p = Probe(total=len(stream.chunks))
    data = memoryview(stream.data)

    # 1. each packet/datagram start, plus a few header bytes in
    for c in stream.chunks[:max_chunks]:
        p.tested += 1
        end = c.offset + c.length
        for k in range(min(skip, c.length - 1) + 1):
            pos = c.offset + k
            for name, (fn, kind, _) in CODECS.items():
                buf = data[pos:end] if kind == "exact" else data[pos : pos + MAX_IN]
                if r := fn(buf, min_out):
                    p.hits[(name, k)].append(Result(name, pos, *r))

    # 2. one compression context for the whole direction (e.g. sync-flushed deflate)
    sample = data[: min(len(data), WHOLE_STREAM_IN)]
    for k in range(min(skip, len(sample)) + 1):
        for name, wbits in (("zlib", 15), ("deflate", -15)):
            d = zlib.decompressobj(wbits)
            try:
                out = d.decompress(sample[k:], MAX_OUT)
            except zlib.error:
                continue
            consumed = len(sample) - k - len(d.unused_data) - len(d.unconsumed_tail)
            if len(out) >= 64 and (consumed >= 0.9 * (len(sample) - k) or len(out) >= MAX_OUT):
                p.whole.append(Result(name, k, consumed, out, d.eof))
        if p.whole:
            break

    # 3. magic numbers anywhere in the stream
    raw = stream.data
    for name, magics in MAGICS.items():
        fn = CODECS[name][0]
        for magic in magics:
            pos, tries = raw.find(magic), 0
            while pos != -1 and tries < 2000:
                tries += 1
                if r := fn(data[pos : pos + MAX_IN], min_out):
                    p.magic[name].append(Result(name, pos, *r))
                pos = raw.find(magic, pos + 1)
    return p


def add_parser(sub) -> None:
    p = sub.add_parser("decompress", help="detect and try zlib/gzip/deflate/zstd/lz4 on a flow's payloads")
    p.add_argument("pcap", nargs="?")
    p.add_argument("--flow", type=int, help="flow number from `a2 streams`")
    p.add_argument("--hex", help="try a hex string instead of a capture (e.g. bytes copied from `a2 dump`)")
    p.add_argument("--dir", choices=("c2s", "s2c", "both"), default="both")
    p.add_argument("--max-chunks", type=int, default=500, help="packets to probe per direction")
    p.add_argument("--skip", type=int, default=8, help="also try this many bytes into each packet")
    p.add_argument("--min-out", type=int, default=16, help="ignore outputs shorter than this")
    p.add_argument("--show", type=int, default=2, help="example outputs per codec")
    p.set_defaults(func=run)


def show_result(r: Result, label: str) -> None:
    end = "" if r.complete else ", no end marker"
    print(f"    {label} {r.consumed} → {len(r.output)} bytes{end}")
    for line in hexdump(r.output[:64]):
        print("      " + line)


def run(args) -> int:
    if args.hex:
        results = try_all(bytes.fromhex(args.hex), args.skip, args.min_out)
        if not results:
            print("nothing decompressed")
        for r in results:
            show_result(r, f"{r.codec} at +{r.offset}:")
        return 0
    if not args.pcap or args.flow is None:
        raise SystemExit("decompress needs <pcap> --flow N, or --hex")

    cap = load(args.pcap, keep={args.flow})
    flow = cap.flow(args.flow)
    print(flow.label())
    for stream in flow.streams():
        if args.dir not in ("both", stream.direction):
            continue
        p = probe(stream, args.max_chunks, args.skip, args.min_out)
        unit = "datagrams" if stream.datagrams else "packets"
        print(f"\n{ARROW[stream.direction]}: probed {p.tested} of {p.total} {unit} at +0..+{args.skip}, "
              f"whole stream, and magic numbers")  # fmt: skip
        for codec, k, rs in p.ranked():
            noise = not CODECS[codec][2] and len(rs) < 0.3 * p.tested
            print(f"  {codec:8} pkt+{k:<3} {len(rs)}/{p.tested}" + ("  (weak check, few hits: likely random)" if noise else ""))
            for r in rs[: 0 if noise else args.show]:
                show_result(r, f"@{r.offset:#x}")
        for r in p.whole:
            print(f"  whole stream: {r.codec} from @{r.offset:#x}")
            show_result(r, "")
        for codec, rs in p.magic.items():
            print(f"  magic scan: {codec} decoded at {len(rs)} place(s), first @{rs[0].offset:#x}")
        print(f"  verdict: {p.verdict() or 'nothing decompressed'}")
    return 0
